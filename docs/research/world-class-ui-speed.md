# Does the UI stack hold, and what makes it feel instant

Research for [#10891](https://github.com/purlis/purlis/issues/10891), part of the map
[#10887](https://github.com/purlis/purlis/issues/10887). Read on 2026-12-29 at commit `19db81d0b5`.
File and line references are to that commit.

**How to read it.** A linked claim was read at its source. **[Inferred]** is this file's own
conclusion. **[Not measured]** says nobody has a number. No app or test was built, run or measured
for this research. The only numbers of ours are ones already recorded in the repo, its issues or its
`benchmarks` branch.

## Answer

**Keep the stack. No layer has been shown unable to feel instant.** On the benchmark Mac, with an
idle app, a plain tab or pane switch paints in 39 to 51 ms against a 100 ms budget. The slow cases
that are measured come from our own code or have no known cause yet; none is traced to the stack.

Three limits are real and have to be designed around:

- Main-thread animation in WebKit runs at 60 Hz.
- WebKit allows 16 live WebGL contexts.
- On Linux, quality depends on the distribution's WebKitGTK version and the GPU driver.

**What is not known:** how the window feels with 50 busy chats. L11 to L15 in `docs/spec.md` (frames,
switch, echo and dialog under load) have benches, but "Last measured" is still empty. That is the
question this ticket asks, so it stays open until they run.

**The best single finding:** a tab with three panes takes about 265 to 312 ms to come back. Our rule
of keeping three terminals makes that tab restart all three each time (see break 1 below).

## What is already measured

Benchmark Mac (MacBookPro18,4, macOS 27.2.1), `macos-max` series on the `benchmarks` branch, 538 runs
from 2026-11-30 to 2026-12-28. The table is the median over the newest 20 runs, each run being the
median of 10 switches. The runs are marked evidence only, because the screen is not the pinned one.
The app is idle, so this says nothing about load.

| L2 case (budget 100 ms) | DOM renderer (shipped) | WebGL |
|---|---|---|
| Tab switch, light tab | 42 ms | 41 ms |
| Tab switch, 5,000 lines of history | 44 ms | 39 ms |
| Pane switch, light pane | 51 ms | 42.5 ms |
| Pane switch, 5,000 lines of history | 49.5 ms | 41.5 ms |
| Tab switch, empty tab | 43 ms | 44 ms |
| Tab switch, view tab | 45.5 ms | 46 ms |
| **Tab switch, three panes, one with history** | **311.5 ms** | **265 ms** |
| **Tab switch, an artifact's tab** | **127.5 ms** | **127 ms** |

The two bold rows are open as [#8820](https://github.com/purlis/purlis/issues/8820).

Two other open problems bear on "hundreds of chats":

- [#5615](https://github.com/purlis/purlis/issues/5615): opening a chat costs more the more are open.
  On a macOS runner, 10 opens went from 28 s at the start to 57 s between 130 and 140 chats. Its cause
  is not known.
- [#10589](https://github.com/purlis/purlis/issues/10589): web content memory was 7.5 GB with 200 chats
  open on Ubuntu, and 7.6 GB after all had closed. Whether our code or WebKit keeps it is not known.

These two are the most likely to change this answer. If either is traced to a layer, that layer is
the one to reopen.

## Layer by layer: keep or change

| Layer | Verdict | Change how we use it |
|---|---|---|
| React 19.3 | **Keep** | Split the project view; trial React Compiler |
| React Aria Components 1.22 | **Keep** | Virtualise the lists that can reach hundreds of rows; keep item identity |
| Tailwind 4.3 | **Keep** | Nothing for speed |
| TanStack Virtual 3.14 | **Keep**, in its one place | Do not spread it; React Aria's `Virtualizer` is for lists of rows that act |
| xterm.js 6 | **Keep**, DOM renderer by default | Keep whole tabs, not three chats; compare WebGL for visible panes under load |
| Tauri 2 and the system web view | **Keep** | Design for 60 Hz; animate only what the compositor runs |

### React

- An update from an external store cannot stay non-blocking:
  "[React will fall back to performing that update as blocking](https://react.dev/reference/react/useSyncExternalStore)".
  Our chat stores use `useSyncExternalStore`. So the way to keep live updates cheap is fewer and
  narrower notifications, not transitions. **[Inferred]**
- We do that. `app/src/heldStore.ts:39-59` tells every store's readers once a frame, in one commit, and
  rows subscribe to their own chat (`app/src/ChatsSection.tsx:2032-2060`).
- `useDeferredValue` makes a re-render
  "[interruptible](https://react.dev/reference/react/useDeferredValue)", and only helps when the slow
  child is wrapped in `memo`. It fits our filter boxes. We use it nowhere, and `startTransition` once
  (`app/src/SkillStudioTab.tsx:276`).
- React Compiler "[is now stable](https://react.dev/learn/react-compiler/introduction)", and is
  recommended for new code. For existing code the advice is to leave hand-written memoisation in place.
  We do not run it: `app/vite.config.ts` calls `react()` with no compiler. Its gain here is
  **[Not measured]**.
- `<Activity>` hides with `display: none` and
  "[destroys their Effects](https://react.dev/reference/react/Activity)". We tried it for project
  switches and rejected it, with the reason at `app/src/PlaneView.tsx:960-964`. That still holds.
- **What would change the verdict:** a profile showing React's own reconciliation, not our component
  shape, taking more than a frame at 50 busy chats.

### React Aria Components

- Its `Virtualizer` works by "[only rendering visible items to the
  DOM](https://react-aria.adobe.com/Virtualizer)".
- A list given `items` and a render function "[automatically memoizes the rendering of each
  item](https://react-aria.adobe.com/collections)", cached "based on the object identity of the list
  item". The installed react-aria 3.53.1 does this with a `WeakMap` keyed by the item object.
- Hand-mapped JSX children get no such cache. Our chats tree is built that way. **[Inferred]**
- Large trees have had real costs: [PR #8774](https://github.com/adobe/react-spectrum/pull/8774) made
  expanding keys faster and says it does not address initial render. This was seen in search results
  only.
- **Keep**, because the known costs have a documented remedy that we already use elsewhere.

### Tailwind

- It needs [Safari 16.4 and Chrome 111](https://tailwindcss.com/docs/compatibility), and uses registered
  custom properties, "[significantly improving performance on large
  pages](https://tailwindcss.com/blog/tailwindcss-v4)".
- It produces a stylesheet at build time, so it adds no script to a press. **[Inferred]**
- Most of our CSS is hand-written (`app/src/App.css` is 10,136 lines). The 72 lines with `:has()` could
  matter to style recalculation, but no evidence says they do. **[Not measured]**

### TanStack Virtual

- A higher `overscan` [takes longer to render but lowers the chance of blank
  rows](https://tanstack.com/virtual/latest/docs/api/virtualizer). We use 8
  (`app/src/ui/list/virtualRows.tsx:45`).
- The React adapter uses `flushSync` by default, and has `directDomUpdates` to
  "[skip React re-renders for scroll-only updates](https://tanstack.com/virtual/latest/docs/framework/react/react-virtual)".
  Try that only if a scroll profile asks for it.
- One wrapper, one caller (`app/src/ui/titlebar/Switcher.tsx:137`), used above 250 rows. It stays for a
  list whose field keeps the focus.
- [Issue #1250](https://github.com/TanStack/virtual/issues/1250) reports a visible jump in iOS-family
  WebKit with measured rows. It was seen in search results only, and its state was not checked.

### xterm.js

- Parsing is sliced: `WRITE_TIMEOUT_MS = 12`, then a
  [`setTimeout`](https://cdn.jsdelivr.net/npm/@xterm/xterm@6.0.0/src/common/input/WriteBuffer.ts). The
  slice is per terminal, so several busy panes can together pass a 16 ms frame. **[Inferred]**
- A terminal out of sight [stops drawing](https://cdn.jsdelivr.net/npm/@xterm/xterm@6.0.0/src/browser/services/RenderService.ts),
  but the write loop has no such check, so it goes on parsing. **[Inferred from the two files]** Each
  kept terminal therefore costs main-thread time while its chat streams.
- The [flow-control guide](https://cdn.jsdelivr.net/gh/xtermjs/xtermjs.org@master/_docs/guides/flowcontrol.md)
  asks for watermarks driven by the `write` callback. Our side reports from that callback: one write per
  pane per frame (`app/src/paneWrites.ts:49-94`), acknowledged once parsed (`:126-139`).
- WebKit has [`maxActiveContexts = 16`](https://cdn.jsdelivr.net/gh/WebKit/WebKit@main/Source/WebCore/html/canvas/WebGLRenderingContextBase.cpp)
  and recycles one past it. ADR 0026 saw twenty panes keep live contexts, so the limit did not bite in
  that test. Treat 16 as the safe ceiling, not as proven behaviour.
- **DOM stays the default.** ADR 0026 found DOM better at a key under load (26 against 34 ms worst) and
  WebGL better at many panes. In the newer series WebGL is within 2 ms on three plain switches, 5 to
  9 ms faster on the other three, and 46 ms faster on three panes. Break 1 may explain part of that last
  gap. Fix it first, then compare both under load.

### Tauri and the web views

- Channels are "[designed to be fast and deliver ordered
  data](https://v2.tauri.app/develop/calling-frontend/)"; events are "not designed for low latency or high
  throughput situations". Terminal output already uses a channel of raw bytes
  (`app/src/SessionPane.tsx:785`, `app/src-tauri/src/lib.rs:3959-3984`).
- A command without `async` [runs on the main thread](https://v2.tauri.app/develop/calling-rust/) by
  default. We classify commands and test the costs (row A1 in `docs/spec.md`).
- **macOS.** WebKit schedules main-thread animation
  "[at 60Hz in Safari](https://webkit.org/blog/18684/threaded-animations-in-safari-27-3/)". A public
  switch for web views is still [an open request](https://bugs.webkit.org/show_bug.cgi?id=294338).
- **Windows.** WebView2's guidance is to
  [keep the GPU on and batch messages](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/performance).
- **Linux.** WebKitGTK 2.54 (September 2026) made
  [damage-aware compositing the default](https://webkitgtk.org/2026/09/16/webkitgtk-2.54-highlights.html).
  Older versions repaint more. **[Inferred]** On NVIDIA, turning off the DMABUF renderer works
  "[at the cost of the faster rendering path](https://v2.tauri.app/develop/debug/linux-graphics/)".
- **The alternative** is to ship Chromium. It would bring the missing measuring tools and one engine.
  Nothing measured here says WebKit cannot meet our budgets, so there is no evidence for that move.

## Practices, and where we stand

### Long lists and trees

| Surface | Drawn in part? |
|---|---|
| All chats (`app/src/AllChats.tsx:293`) | Yes |
| Theme parts (`app/src/settings/themeParts.tsx:336`) | Yes |
| Title bar switcher (`app/src/ui/titlebar/Switcher.tsx:137`) | Yes, above 250 rows |
| **Chats of this project** (`app/src/ChatsSection.tsx:1264`) | **No** |
| **Asks** (`app/src/Inbox.tsx:980`) | **No** |
| Files and found files (`app/src/Explorer.tsx:949`, `1163`, `1372`, `1614`) | No |
| Repos and branches (`app/src/Explorer.tsx:1700`) | No |

`content-visibility: auto` is the lighter tool for long pages that are not lists. It
[skips layout and paint off-screen](https://web.dev/articles/content-visibility), and Safari has it
from [version 18](https://cdn.jsdelivr.net/gh/mdn/browser-compat-data@main/css/properties/content-visibility.json).
We use it nowhere.

### Live updates

Followed: updates batched per frame, rows that read their own chat, projects off screen not drawn again
(`app/src/PlaneView.tsx:966`), and draw counts held by tests (rows W1 and W2).

### Animation

| Property | WebKit | Chromium and WebView2 | WebKitGTK |
|---|---|---|---|
| `transform`, `opacity`, `filter`, `translate`, `scale`, `rotate` | [Off the main thread](https://webkit.org/blog/18684/threaded-animations-in-safari-27-3/) in Safari 27.3 | `transform` and `opacity` [stay on the compositor](https://web.dev/articles/animations-guide); the rest not checked | Exact list not checked |
| `linear()` and `steps()` easing | Main thread in 27.3 | Not checked | Off the main thread [from 2.54](https://webkitgtk.org/2026/09/16/webkitgtk-2.54-highlights.html) |
| `width`, `height`, `left`, `top`, padding | Main thread, with layout | [Needs layout](https://web.dev/articles/avoid-large-complex-layouts-and-layout-thrashing) | Same **[Inferred]** |
| `background-position`, `box-shadow`, colours | Main thread, with paint **[Inferred]** | Paint **[Inferred]** | Same **[Inferred]** |

The WebKit post speaks of Safari 27.3. It does not say whether an app's web view, or macOS in
particular, gets the same. Test before relying on it.

For the redraw of spacing, rows and motion in this map:

1. Animate only `transform` (or `translate`, `scale`, `rotate`) and `opacity`.
2. Use `cubic-bezier()`, which is already the shell's one ease. Do not use `linear()` springs.
3. Answer a press in the next frame, with no wait for data. Commit `56447aeabf` made every button in the
   window show its press.
4. Avoid `backdrop-filter`: it "[forces the engine to perform more rendering
   passes](https://webkit.org/blog/3632/introducing-backdrop-filters/)". We have none today. Keep it so.
5. A shadow that appears should be a layer that fades in, not an animated `box-shadow`. **[Inferred]**

## Practices we break today

Ordered by expected effect. The effect of each is **[Not measured]** unless a number is given.

1. **A tab with three panes restarts every terminal when you come back to it.**
   `app/src/keptTerminals.ts:25` keeps the last 3 *chats*, and `app/src/SessionPane.tsx:315-328` marks
   and takes them one pane at a time. Leaving for a one-chat tab evicts the first pane's terminal. On the
   way back, showing the first evicts the second, and showing the second evicts the third. Replaying the
   rule in a small script gives 3 restarts per return when 3 are kept, and 0 when 4 are. The bench
   switches exactly this way (`app/e2e/bench/burst.bench.ts:291`). It probably explains much of the 265 to
   312 ms row, but no trace proves that. **[Inferred]** Fix: keep whole tabs, or mark all the panes of a
   tab as shown before evicting any, with a cap on memory.
2. **The chats tree draws every row** (`app/src/ChatsSection.tsx:1264`), with children mapped by hand
   (`:925-1010`, `:1272-1294`), though 200 open chats is the target. Drawing it in part needs the list to
   own its scroller. It is a candidate cause for #5615, not a proven one.
3. **Asks draws every row** (`app/src/Inbox.tsx:980`), and watches its whole subtree for changes
   (`:731-737`).
4. **All chats defeats React Aria's item cache.** `app/src/AllChats.tsx:302` makes a new `{ id, chat }`
   for every chat on every render, so every item is a cache miss and the render function runs again for all
   of them, those out of sight included. Fix: build the items in the `useMemo` that builds `listed`, and
   pass `dependencies` for what the row reads from outside.
5. **One component holds the project.** `PlaneView` runs from `app/src/PlaneView.tsx:996` to about
   `:13970`, with about 123 `useState`, 117 effects and 417 `useMemo` or `useCallback` calls. Any state it
   owns re-runs all of it. The tests stop needless draws, not the price of a needed one. Fix: move state
   down to the surface that shows it as each surface is redrawn, not as a rewrite.
6. **Animations that lay out or paint each frame:**
   - `app/src/ui/meter/meter.css:88-99`: `background-position-x`, without end, while something runs.
   - `app/src/App.css:10080-10092`: `inset-inline-start`, without end, while a page loads.
   - `app/src/ui/rail/rail.css:311`: `inline-size`, which resizes the work beside it. Terminals wait for
     the end of it (`app/src/railSlide.ts`), so the cost is layout, not refits.
   - `app/src/ui/pane-preview/pane-preview.css:37` and `:81`, `app/src/paneFrame.css:918`: place and size
     while dragging a pane.
   - `app/src/ui/field/field.css:200-203` and `:222`: padding, shadow and height of a foot-strip text box.
   - `app/src/ui/meter/meter.css:70`: `inline-size` as a value changes.
   - `app/src/ui/chat-mark/chat-mark.css:95-101`: `box-shadow`, twice, when a chat needs you.

   The first two matter most, because they never stop while they show. Both can be a `transform`.
7. **A frame loop and a 100 ms timer run for the life of the window**, to catch stalls
   (`app/src/slowLog.ts:443-464` and `:504-527`, started at `app/src/main.tsx:111`). WebKit's post on
   power shows [how page activity uses energy](https://webkit.org/blog/8970/how-web-content-can-affect-power-usage/).
   The loop earns its place as the only field evidence we have. Consider running it only while a chat is
   hot.
8. **The shipped window uses React's profiling build** (the `react-dom/profiling` alias in
   `app/vite.config.ts`). React says profiling "[adds some additional
   overhead](https://react.dev/reference/react/Profiler)". This is deliberate, and lets a stall name its
   cause. Weigh it once with a benchmark.
9. **We use a deprecated option.** `estimatedRowHeight` at `app/src/ui/list/List.tsx:924` and
   `app/src/ui/tree/Tree.tsx:515` is marked deprecated in the installed react-stately 3.51.0, in favour of
   `estimatedRowSize`. No speed effect.

## How to measure

### What each web view can tell us

| Measure | WebKit (macOS) | WebView2 | WebKitGTK |
|---|---|---|---|
| Press to paint: Event Timing | [Safari 26.2](https://webkit.org/blog/17640/webkit-features-for-safari-26-2/) and later | Yes | [2.52](https://webkitgtk.org/2026/03/18/webkitgtk-2.52-highlights.html) and later |
| Layout jumps: `layout-shift` | [No](https://cdn.jsdelivr.net/gh/mdn/browser-compat-data@main/api/LayoutShift.json) | Yes | No **[Inferred]** |
| Long tasks | [No](https://cdn.jsdelivr.net/gh/mdn/browser-compat-data@main/api/PerformanceLongTaskTiming.json) | Yes | No **[Inferred]** |
| Long animation frames | [No](https://cdn.jsdelivr.net/gh/mdn/browser-compat-data@main/api/PerformanceLongAnimationFrameTiming.json) | Yes | No **[Inferred]** |
| Dropped frames | Web Inspector, by hand; our frame loop sees main-thread gaps only | DevTools trace | As macOS **[Inferred]** |

The WebView2 column takes Chrome's support as its own. **[Inferred]**

- **Press to paint.** We use no `PerformanceObserver` today; the window's timings are our own clock and
  `requestAnimationFrame`. Event Timing would give press-to-paint for each press, by one standard, in all
  three engines. It rounds to [8 ms and has a 16 ms floor](https://developer.mozilla.org/en-US/docs/Web/API/PerformanceEventTiming),
  and [ignores scripted events](https://www.w3.org/TR/event-timing/), so tests must send real input.
- **Dropped frames.** Chrome's team says [polling with `requestAnimationFrame` is not a good
  idea](https://web.dev/articles/smoothness), since it misses some animation updates. Our L11 and stall
  log measure whether the main thread is free. That is worth having, but it is not smoothness.
- **Layout jumps.** In WebKit, compare the boxes of named landmarks before and after an update. In
  Chromium, read `layout-shift`, and count shifts right after a press too, which
  [the web score leaves out](https://web.dev/articles/cls).
- **Targets.** [100 ms to answer](https://web.dev/articles/rail) fits our L2. The web's
  [200 ms "good"](https://web.dev/articles/inp) is too loose for a desktop app. **[Inferred]**

### What can run in CI on free runners

Standard GitHub runners are
[free on public repositories](https://cdn.jsdelivr.net/gh/github/docs@main/data/reusables/actions/supported-github-runners.md).
ADR 0086 records identical runs on the shared macOS ones differing by up to 46%. So counts can gate a
pull request there, and times cannot.

| Measure | Free runner | How |
|---|---|---|
| Draws, commits, commands and listeners per action | **Gate** (today: W1, W2, `*.cost.test.tsx`) | jsdom |
| Terminals started on returning to a tab of several panes | **Gate** (new) | jsdom; should have caught break 1 |
| Rows in the document at 200 chats and 200 asks | **Gate** (new) | A story in real Chromium and WebKit |
| Animated properties outside `transform`, `opacity` and colour | **Gate** (new), with today's cases listed | A check over the CSS |
| `linear()` easing and `backdrop-filter` | **Gate** (new) | Same check |
| Layout jumps on a live update | **Gate** (new) | `layout-shift` in Chromium stories; landmark boxes in WebKit |
| Script and stylesheet size | **Gate** (new) | Build output |
| What a core answer costs | **Gate** (today: A1) | Rust tests |
| Long tasks, Event Timing | **Report**, or base against head in one job with a wide margin | Chromium; Event Timing in WebKit too |
| Web content memory after closing chats | **Report** (`stress`, #10589) | macOS and Ubuntu |
| Window switch, echo and frames in ms (L1's window half, L2, L11 to L14) | **No** | Benchmark Mac, after merge (ADR 0086) |
| Smoothness, 120 Hz, covered windows, NVIDIA and DMABUF | **No** | A real machine, by hand |

Playwright's WebKit is [built from WebKit's main branch, with
patches](https://cdn.jsdelivr.net/gh/microsoft/playwright@main/docs/src/browsers.md). It is neither Safari
nor our web view, so a green there is about markup and counts, not speed on a user's Mac.

## What to do, in order

1. Fix break 1, with its count test. Then read the three-pane row on the benchmark Mac again.
2. Record L11 to L15 there. Until then nobody can say the window is instant under load.
3. Find the causes of #5615 and #10589 with a profile and a heap snapshot.
4. Draw the chats tree and Asks in part, as part of redrawing them, and fix the item cache in All chats.
5. Add the CSS motion check before the new motion is drawn, so the new look starts clean.
6. Trial React Compiler on one surface, held by the draw counts.

## Strongest objection, and what would reverse this

**Objection:** every fast number here is from an idle app on a strong Mac. The stated need is hundreds of
chats and many live panes, and the two issues closest to it (#5615, #10589) are bad and unexplained.
"Keep" could be comfort, not evidence.

**Reply:** true, and so the verdict is "not shown to fail", not "proven". But breaks 1 to 5 are ours, and
a new layer would carry them over and make the cause harder to find.

**Reversed by** any of these, once breaks 1 to 4 are fixed:

- L11 to L14 missed on the benchmark Mac, with a trace that puts the time inside a library or the engine.
- The heap of #10589 held by WebKit with nothing of ours keeping it.
- WebKitGTK or WebView2 missing the budgets on ordinary hardware that WebKit on a Mac meets.

## Gaps

- **Not measured:** anything on Windows, anything on Linux beyond the issues cited, and any load case.
- **Not opened:** GitHub's pages for React Aria, TanStack Virtual and xterm.js. Items marked "search
  results only" need a second look.
- **Read through a mirror:** xterm.js, WebKit, Playwright, GitHub docs and browser-compat-data were read on
  jsDelivr, since the original hosts were refused. `@main` links show the newest code, not a release.
- **No first-party source found** for 120 Hz in a macOS web view, GPUs on free macOS runners, or which
  Safari each WebKitGTK version matches.
- The counts in break 5 are text counts, so they are close, not exact.
