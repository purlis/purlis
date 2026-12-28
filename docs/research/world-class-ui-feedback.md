# The numbers behind feedback and motion that feel right

Research for [#10892](https://github.com/purlis/purlis/issues/10892), part of the map in
[#10887](https://github.com/purlis/purlis/issues/10887). Read on 2026-12-29 against `main` at
`19db81d0b5`. It builds on `docs/research/world-class-ui-speed.md` (#10891), which says which properties to
animate; this file says when and for how long.

Marks: **[Study]** measured on people. **[Guideline]** a platform or a design group says so.
**[Default]** what a widely used library or platform ships. **[Inferred]** our own judgement. A number with
no mark is a fact about our code or about the installed React Aria.

## Answer

Most of our numbers are inside the published ranges. Four things are not right:

1. **A pressed button has no pressed look.** React Aria sets `data-pressed`, but
   `app/src/ui/button/button.css` has no rule for it. Under the pointer the button is already drawn hovered,
   so pressing changes nothing until the working mark comes at 150 ms.
2. **The tooltip's "next one opens at once" works in only part of the window.** List rows, table cells,
   links in a pane and menu rows run timers of their own and wait the full delay on every target.
3. **A loading mark has no minimum stay, and most views have no delay before one.** Work that takes
   160 ms shows the button's mark for about 10 ms.
4. **Reduced motion stops every spinner.** A still spinner looks the same as a stuck one, so only its words
   carry the meaning.

The ticket says a button shows it is working only when its owner says so. That is out of date: since
#10789 an `onPress` that returns a promise shows it by itself, after 150 ms.

The short rule: **answer the press in the next frame, stay quiet for 300 ms, then show something still,
move only after a second, and keep anything shown for at least 300 ms.** A button's mark is the one
exception: it may turn as soon as it shows. **[Inferred]** from the sources below.

## Tooltips

| Source | Before showing | After leaving | Moving to a neighbour |
|---|---|---|---|
| [Windows control](https://learn.microsoft.com/en-us/windows/win32/controls/ttm-setdelaytime) **[Default]** | 500 ms | not given | 100 ms |
| [NN/g](https://www.nngroup.com/articles/timing-exposing-content/) **[Guideline]** | 300 to 500 ms | 500 ms | not given |
| [Radix](https://www.radix-ui.com/primitives/docs/components/tooltip) **[Default]** | 700 ms | not given | at once, within 300 ms |
| [Base UI](https://base-ui.com/react/components/tooltip) **[Default]** | 600 ms | 0 ms | at once, within 400 ms |
| React Aria, installed (react-stately 3.51.0) **[Default]** | 1,500 ms | 500 ms | at once, within 500 ms or the close delay if longer |
| **purlis, shared tooltip** | 500 ms | 300 ms | at once, within 500 ms (React Aria's) |
| **purlis, list rows, table cells, pane links** | 500 ms | 300 ms | **500 ms again** |
| **purlis, menu rows** | 600 ms | 300 ms | **600 ms again** |
| **purlis, a chat's card** | 500 ms | 150 ms | at once, within 300 ms |

- **Keep 500 ms.** It is the Windows default, the top of NN/g's range, and shorter than the three
  libraries' defaults. We found no study that picks one value.
- **Keep 300 ms after leaving.** WCAG 1.4.13 wants the pointer to be able to
  [move onto the tooltip](https://www.w3.org/WAI/WCAG22/Understanding/content-on-hover-or-focus.html), and
  gives no time. 300 ms should be enough to cross our 10 px gap, and zero would close it on the way.
  **[Inferred]**
- **Share one warm-up.** The separate timers are in `app/src/ui/list/RowTip.tsx:112-119`,
  `app/src/ui/table/CellWords.tsx:243`, `app/src/PaneLinkSurfaces.tsx:209` and
  `app/src/ui/menu/MenuTip.tsx:75`. The chat card (`app/src/chatCard.ts:20`) has a warm-up, but its own.
  One risk: in a long list, warm row tooltips could flicker as the pointer runs down it. Try that in the
  prototype first. **[Inferred]**
- **Keep: the keyboard's focus opens at once, with no fade.** React Aria opens
  [instantly on focus](https://react-aria.adobe.com/Tooltip), and skips any animation between neighbours.
- **A press closes it.** React Aria closes a tooltip when its target is pressed. #10826 (a tooltip over an
  opened menu) is a separate bug and was not looked into here.
- **What it says matters too.** Apple asks for
  [60 to 75 characters at most, and not the control's name again](https://developer.apple.com/design/human-interface-guidelines/offering-help).
  Vercel calls tooltips [a last resort](https://vercel.com/design/guidelines).

Menus that open by resting are a separate kind: the tab chip after 350 ms (`app/src/tabRest.ts:15`), the `+`
list after 160 ms (`app/src/newTabList.ts:26`), and React Aria's submenu after 200 ms by default. The `+`
list is quick enough to open on a pass across the strip. Move it to 300 ms, the bottom of NN/g's range.
**[Inferred]**

## Answering a press

- **100 ms is the ceiling** for something to feel immediate:
  [NN/g](https://www.nngroup.com/articles/response-times-3-important-limits/) and
  [RAIL](https://web.dev/articles/rail) **[Guideline]**.
- **30 to 85 ms** is the advised delay for a picture answering a touch button, "low enough, but not too low":
  [Kaaresoja's thesis](https://theses.gla.ac.uk/7075) **[Study]**. It is about phones, so for a mouse it is
  only a hint. We read the abstract only.
- RAIL also asks for [feedback on anything over 50 ms](https://web.dev/articles/rail).

So the pressed look belongs in the next frame, with no fade in: about 16 ms at 60 Hz. Letting go may fade
over 100 ms. **[Inferred]** React Aria gives the state for free, and its own example
[shrinks a pressed button to 95%](https://react-aria.adobe.com/Button). We should change the ground instead:
our rule is that a state never changes size (#2800), and a shrinking button is restless in a dense window.
**[Inferred]** The tab bar and some cards already draw a pressed look; the button does not.

## Work that takes longer

### When a mark appears

| Source | Says |
|---|---|
| [NN/g, response times](https://www.nngroup.com/articles/response-times-3-important-limits/) **[Guideline]** | No special feedback from 0.1 to 1 s; over 1 s show it is working; over 10 s show how far |
| [NN/g, progress](https://www.nngroup.com/articles/progress-indicators/) **[Guideline]** | A looping mark is distracting for anything under 1 s |
| [Atlassian spinner](https://atlassian.design/components/spinner/usage) **[Guideline]** | Only if the wait is expected to be over 1 s |
| [React Spectrum button](https://react-spectrum.adobe.com/Button) **[Default]** | Spinner after 1 s |
| [Vercel](https://vercel.com/design/guidelines) **[Guideline]** | Show after about 150 to 300 ms, keep for about 300 to 500 ms |
| [Windows](https://learn.microsoft.com/en-us/windows/win32/uxguide/progress-bars) **[Guideline]**, written for Windows 7 | Two seconds or more needs feedback; a bar after five |
| **purlis, a button** | After 150 ms, no minimum stay |
| **purlis, the `Pending` line** | At once, no minimum stay |
| **purlis, Skill studio (`ReadingRows`)** | Still placeholder rows at once, words after 1 s |

The sources disagree, from 150 ms to 1 s. We settle it by what is shown. **[Inferred]**

- **Button:** pressed look at once, turning mark after **300 ms**, kept at least **300 ms**. Today's 150 ms
  also has to stand in for the missing pressed look; with that look in place it can wait longer. A full
  second is too long here: #10789 reported people pressing again when they saw no change.
- **A view or a list:** nothing for **300 ms**, then still placeholders or a quiet line, kept at least
  **300 ms**. Movement after **1 s**.
- **Over 10 s:** say how far, or which step. If neither is known, say how long it has run and offer a way
  out.
- **The minimum stay delays only the picture.** The button takes the next press as soon as the work ends, and
  a failure is shown at once. A result that replaces the mark in the same place may wait out the 300 ms. We
  found no study for the minimum; it is common practice.

React Aria has no timing for this. It keeps a pending button focusable and announces it, and
[advises `opacity: 0`](https://react-aria.adobe.com/Button) to delay the picture while a screen reader still
hears it. Ours delays both (`app/src/ui/button/Button.tsx:270`), which is quieter for fast work and fine to
keep. **[Inferred]** React's `Suspense` shows new content
[at most once every 300 ms](https://react.dev/reference/react/Suspense). That limits how often content
appears; we found no delay before the fallback, though Vercel's page says React handles both.

### Skeleton, spinner or nothing

The study we could check does not show that skeletons feel faster.
[Mejtoft and others, 2018](https://dl.acm.org/doi/10.1145/3232078.3232086) **[Study]**: skeletons scored
higher on average for perceived speed, people with spinners found the article faster, and **no difference was
significant**. We read the abstract only, through
[Semantic Scholar](https://api.semanticscholar.org/graph/v1/paper/DOI:10.1145/3232078.3232086?fields=title,abstract,year,venue).
A 2017 test by Viget is often quoted against skeletons. Its page refused us, so we do not rely on it.

So choose by what keeps the layout still, not by speed. **[Inferred]**

| Wait | Show |
|---|---|
| Under 300 ms | Nothing. Keep the old content where there is some |
| New view whose shape is known, 300 ms to 10 s | Still placeholders, the size of the real rows. NN/g keeps skeletons for [full pages](https://www.nngroup.com/articles/skeleton-screens/), and finds them annoying under 1 s, which is why ours must not move |
| One part, or a shape not known | One quiet line with a mark |
| An act (send, push, save) | The mark in the button. Never a skeleton: NN/g says it [makes no sense](https://www.nngroup.com/articles/skeleton-screens/) for a process |
| Content that is being read again | Keep it, with no mark until 1 s |

No shimmer: it moves without end over a large area, and Atlassian advises against it for
[short loads and dense lists](https://atlassian.design/components/skeleton/usage). Our placeholders are
already still.

## Showing the result before it is confirmed

The common advice is to do it when success is likely, and on failure
[show an error and roll back or offer Undo](https://vercel.com/design/guidelines) **[Guideline]**. React's
`useOptimistic` [goes back by itself](https://react.dev/reference/react/useOptimistic), but the message to the
person is ours to write. TanStack Query offers
[a snapshot put back on error](https://tanstack.com/query/latest/docs/framework/react/guides/optimistic-updates).
React Aria offers nothing here, as far as we found.

**purlis today:** Settings already does it. The new value shows while it is written, and a refusal shows what
is on disk with the reason (`app/src/settings/driver.ts`, `app/src/settings/SettingsTab.tsx:1406`). Acts on
Asks deliberately do not (#10789). We did not survey every other act.

The rule we suggest **[Inferred]**:

- **Yes** where the act is local, almost never refused, and can be undone: a setting, pin, rename, reorder,
  fold, dismiss.
- **No** where it leaves the machine, grants something, or cannot be undone: push, merge, allow, delete,
  send to a runner. Show it working and never say "done" early.
- **On failure:** put the old value back in the same place, say why next to it, keep what the person typed,
  and offer the act again. Do not use a message elsewhere that goes away by itself.
- After 1 s without an answer, mark the value as still saving.

Undo stands for 8 s (`app/src/undo.ts:9`). We found no source for that length.

## Motion

### How long

| Source | Small feedback | A surface arriving | Larger |
|---|---|---|---|
| [NN/g](https://www.nngroup.com/articles/animation-duration/) **[Guideline]** | about 100 ms | 200 to 300 ms | 400 is very slow, 500 "a real drag" |
| [Windows](https://learn.microsoft.com/en-us/windows/apps/design/motion/timing-and-easing) **[Default]**, by step and not by use | 83 ms (faster) | 167 ms (fast) | 250 ms (normal) |
| [Carbon](https://carbondesignsystem.com/elements/motion/overview/) **[Default]** | 70 to 110 ms | 150 to 240 ms | 400 ms |
| React Aria's examples ([popover](https://react-aria.adobe.com/Popover), [fold](https://react-aria.adobe.com/Disclosure)) | 200 ms | 200 ms in, 150 out | 250 ms for a fold |
| **purlis theme** | `quick` 150 | `enter` 160, `swap` 180 | `reveal` 220, `open` 240, `slide` 260 |

- NN/g adds that leaving should be shorter than arriving, and that
  [the more often it plays, the shorter it should be](https://www.nngroup.com/articles/animation-duration/).
- Apple says to [avoid motion on things people do often](https://developer.apple.com/design/human-interface-guidelines/motion),
  and never to make them wait for it.

For a tool used all day that points to the low end: `quick` 100, `enter` and `swap` 150, and 200 for `reveal`,
`open` and `slide`. Three steps that can be told apart are easier to keep even than six between 160 and 260 (`leave`, 200, is the sixth and may stay).
`settle` (280) marks an answer arriving and may stay. **[Inferred]**

### The curve

Things that arrive should start fast and slow down.
[NN/g](https://www.nngroup.com/articles/animation-duration/),
[Windows](https://learn.microsoft.com/en-us/windows/apps/design/motion/timing-and-easing)
(`cubic-bezier(0, 0, 0, 1)`) and [Carbon](https://carbondesignsystem.com/elements/motion/overview/)
(`cubic-bezier(0, 0, 0.38, 0.9)`) agree. Ours, `cubic-bezier(.22, .8, .24, 1)`, is of that kind: by our own
sums it has covered 73% of the way after a quarter of the time, and 94% after half. Keep it. It also means a
200 ms arrival is nearly done after 100 ms.

One study points the other way for one case. For following a **moving object** among others, a slow start and a
slow end did best ([Dragicevic and others, 2011](https://cs.au.dk/~elm/pdf/timedistort.pdf)) **[Study]**: 12
people, moving points, one-second animations. Its authors say it is hard to know whether it holds at very
different lengths. It could matter if a row ever travels to a new place in a list, not for popovers.

### By part

- **Popovers and menus.** Today: 160 ms, a fade and a quarter of a rem, and gone at once on close. Keep all of
  it, at 150 ms. A fade out would hold a closed menu over the work, since React Aria waits for exit animations
  before it removes the surface.
- **Folding rows.** Today the rows appear at once, and so does the turned chevron. `docs/design-system.md` and
  `app/src/theme/motion.ts` say a chevron turns over `quick`, but only the panel's view list does it
  (`app/src/ui/panel/panel.css:578`); `disclosure.css` and `tree.css` have no transition. Turn the chevron over
  100 ms everywhere. Leave the height alone: React Aria offers `--disclosure-panel-height` to animate it, but
  that is layout on each frame, which #10891 rules out, and folds happen often.
- **Panes.** Size changes at once, as today, so a terminal is fitted once. What arrives may fade and slide a
  little over 200 ms. Closing has no motion. The rail animates its width (`app/src/ui/rail/rail.css:311`),
  which #10891 already lists to fix.
- **Input is never held** while something moves. This is already our rule.

## Reduced motion

- The media query says the person prefers an interface that
  [removes **or replaces**](https://www.w3.org/TR/mediaqueries-5/#prefers-reduced-motion) motion that causes
  discomfort.
- WCAG 2.3.3 (level AAA)
  [does not count changes of colour or opacity](https://www.w3.org/WAI/WCAG22/Understanding/animation-from-interactions.html)
  as motion.
- WebKit's team advises to [remove only what is known to trigger](https://webkit.org/blog/7551/responsive-design-for-motion/),
  since removing everything can confuse. It names zooming, spinning and motion at the edge of sight, among
  others.
- Apple says a progress mark should
  [keep moving](https://developer.apple.com/design/human-interface-guidelines/progress-indicators), so people
  know something is still happening.
- NN/g goes the other way: [remove animations](https://www.nngroup.com/articles/animation-duration/).

**purlis today** sets every duration to 0 and stops every loop, in one place (`app/src/theme/motion.ts`,
`app/src/theme/reduced-motion.css`). That is safe. Two changes would be better **[Inferred]**: a spinner
becomes a slow change of opacity (our `breathe`, 1,600 ms), so "working" still differs from "stuck"; and short
fades of 100 ms or less may stay. Slides, scaling, bounces and knocks stay off. Having one place makes this
cheap, but it reverses a written decision in `docs/design-system.md` ("Reduced motion is the layer's job,
once").

WCAG 2.2.2 also asks for a way to stop motion that
[starts by itself, lasts over 5 s and sits beside other content](https://www.w3.org/WAI/WCAG22/Understanding/pause-stop-hide.html),
unless it is essential. Our running marks can last minutes. Whether the Reduce motion setting counts as that
way is not checked here. Fewer turning marks at once is the calmer answer either way. **[Inferred]**

## Strongest objection, and what would reverse this

**"Raising the button's mark from 150 to 300 ms makes purlis feel slower."** If the pressed look is too quiet
to notice, that is right. So the pressed look comes first, and 150 ms stays until it is in.

These numbers are guidelines and defaults, not measurements of our window. Three things would change them:

- The people who try real tasks (#10911) press twice, or say a view looks dead before 300 ms.
- Timings show most acts end between 300 and 600 ms. Then the delay decides whether marks flash all day, and it
  should move past that.
- The prototype shows 200 ms panels as abrupt at large sizes.

## Gaps

- **Not opened:** the full text of the Kaaresoja and Mejtoft papers, Viget's article (HTTP 429), and
  Material 3's motion page (it came back empty).
- **Not used:** the source code of other projects on GitHub, which this chat may not read. VS Code's hover
  delay is missing for that reason; its settings page does not give it. Library defaults are from their
  documentation, and React Aria's from the copy installed for the app.
- **Not found:** Apple's tooltip delay, any study of a minimum stay, any study of tooltip delay on a desktop,
  any source for how long Undo should stand.
- **Not measured:** nothing was run. "Today" is read from the code.

## Every event in one table

| Event | purlis today | Recommended | Source |
|---|---|---|---|
| Tooltip opens, pointer | 500 ms; menu rows 600 | **500 ms** everywhere | [Windows](https://learn.microsoft.com/en-us/windows/win32/controls/ttm-setdelaytime), [NN/g](https://www.nngroup.com/articles/timing-exposing-content/) |
| Tooltip opens, keyboard | At once; menu rows 600 ms | **At once**; menu rows as the pointer | [React Aria](https://react-aria.adobe.com/Tooltip), inferred |
| Tooltip closes on leaving | 300 ms; chat card 150 | **300 ms** | Inferred; must be [reachable](https://www.w3.org/WAI/WCAG22/Understanding/content-on-hover-or-focus.html) |
| Tooltip on a neighbour | At once within 500 ms; full wait on rows, cells, links and menus | **At once within 500 ms**, one shared warm-up | React Aria default, [Radix](https://www.radix-ui.com/primitives/docs/components/tooltip), [Base UI](https://base-ui.com/react/components/tooltip) |
| Menu opened by resting | 160 ms (`+`), 350 ms (tab chip) | **300 to 350 ms** | [NN/g](https://www.nngroup.com/articles/timing-exposing-content/) |
| Press is answered | No pressed look on buttons | **Next frame**, never over 100 ms | [NN/g](https://www.nngroup.com/articles/response-times-3-important-limits/), [RAIL](https://web.dev/articles/rail) |
| Button's working mark | After 150 ms | **After 300 ms**, once the pressed look exists | [Vercel](https://vercel.com/design/guidelines), inferred |
| View's loading mark | At once | **Still at 300 ms, moving at 1 s** | [Vercel](https://vercel.com/design/guidelines), [NN/g](https://www.nngroup.com/articles/progress-indicators/), inferred |
| A shown mark stays | No minimum | **At least 300 ms** | [Vercel](https://vercel.com/design/guidelines), common practice |
| Long work | Not surveyed | **How far or which step, from 10 s** | [NN/g](https://www.nngroup.com/articles/response-times-3-important-limits/) |
| New view loading | A line; placeholders in Skill studio | **Still placeholders if the shape is known**, else a line | [NN/g](https://www.nngroup.com/articles/skeleton-screens/), inferred |
| Result before confirmation | Settings yes, Asks no | **Local and undoable only** | [Vercel](https://vercel.com/design/guidelines), inferred |
| That result is refused | Settings: the saved value again, with the reason | **Same, everywhere, at once** | [React](https://react.dev/reference/react/useOptimistic), [Vercel](https://vercel.com/design/guidelines) |
| Tab, switch or chevron changes | 150 ms; tree and disclosure chevrons 0 | **100 ms** | [NN/g](https://www.nngroup.com/articles/animation-duration/), [Carbon](https://carbondesignsystem.com/elements/motion/overview/) |
| Popover, menu or dialog arrives | 160 ms | **150 ms** | [Windows](https://learn.microsoft.com/en-us/windows/apps/design/motion/timing-and-easing), [Carbon](https://carbondesignsystem.com/elements/motion/overview/) |
| Popover, menu or dialog leaves | At once | **At once** | Inferred; shorter than arriving, per [NN/g](https://www.nngroup.com/articles/animation-duration/) |
| Rows fold | At once | **At once** | [Apple](https://developer.apple.com/design/human-interface-guidelines/motion), #10891 |
| Side panel or bottom half arrives | 240 and 220 ms | **200 ms**, fade and slide, never size | [Carbon](https://carbondesignsystem.com/elements/motion/overview/), #10891, inferred |
| Rail or workspace slides | 260 ms | **200 ms** | [NN/g](https://www.nngroup.com/articles/animation-duration/), inferred |
| Curve for arriving | `cubic-bezier(.22, .8, .24, 1)` | **Keep** | [NN/g](https://www.nngroup.com/articles/animation-duration/), [Windows](https://learn.microsoft.com/en-us/windows/apps/design/motion/timing-and-easing) |
| Reduced motion | Everything 0 ms, spinners stop | **No movement; fades up to 100 ms; spinners fade slowly** | [WCAG 2.3.3](https://www.w3.org/WAI/WCAG22/Understanding/animation-from-interactions.html), [WebKit](https://webkit.org/blog/7551/responsive-design-for-motion/), inferred |
