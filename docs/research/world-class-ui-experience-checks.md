# How to check the experience, not only the mechanics

Research note, 2026-12-29, for [#10911](https://github.com/purlis/purlis/issues/10911), part of the
map [#10887](https://github.com/purlis/purlis/issues/10887).

## The answer

No tool or model can say whether the window is calm. What can be done cheaply is three things:

1. **Stop it getting worse without anyone noticing.** Picture the whole window in a few fixed
   scenes, count what is on it, and fail on layout jumps and slow answers. Machines do this well.
2. **Point a person at the places worth looking.** Language models can do this, as sources of
   candidates. They miss most problems and invent some, so they never pass or fail a change.
3. **Have a person judge.** The maintainer looks at the same scenes before each stable release, and
   a few times a year three to five people who did not build it try real tasks.

The [layered proposal](#proposal) gives each a cost and a blind spot.

## How to read this note

- **[read]**: read this session in the source linked, or in its abstract where the note says so.
- **[second-hand]**: the source linked quotes or summarises the original, which I could not open.
- **[mine]**: my inference or a suggested value. No source backs it.

Pages were read by helper agents and I checked a few key figures in the papers' own text. Studies
of language models age fast: most used GPT-4 or GPT-4o. None tested a dense desktop developer tool.
What could not be read is under [Gaps](#gaps).

## What is checked today

| Check | Scope | Where |
| --- | --- | --- |
| Renders, keyboard path, axe at WCAG 2.2 AA, faded words, screenshot | one component story at a time, in 12 theme cells and 2 browsers | [`stories.yml`](../../.github/workflows/stories.yml), [`component-stories.md`](../component-stories.md) |
| axe on the real window in about a dozen states (a chat open, two panes, palette, menu, Inbox, Explorer, Settings) | whole window | [`axe.e2e.ts`](../../app/e2e/specs/axe.e2e.ts) |
| No region is first drawn in the wrong place at start | whole window, start only | [`layout.layout.e2e.ts`](../../app/e2e/specs/layout.layout.e2e.ts) |
| Felt speed: keystroke, tab and chat switch, dialog open, longest frame | whole window; most rows are measured outside pull requests | rows L1 to L17 in [`spec.md`](../spec.md), [ADR 0086](../adr/0086-every-performance-budget-names-the-job-that-measures-it-and-ci-holds-charters-own-cost-by-regression.md), [`budget-run.yml`](../../.github/workflows/budget-run.yml) |
| Colours from tokens only, copy rules, controls from the families | source | lint and guard tests |

There are 254 story files and 37,080 baseline pictures. Six recent successful `stories` runs were
sampled; the five that ran the shards took 19 to 24 minutes.

**What is missing:** I found no picture of the whole window compared with a baseline, no count of
how much is on it, no check for things that move after an action, no regular look by a person,
and no trial with someone who did not build it. The axe spec already drives the window to the
states a whole-window check needs. **[mine]**

## 1. Heuristic reviews

A reviewer walks the interface against a short list of principles.

- One evaluator found 35% of the usability problems on average, over six projects. Nielsen advises
  three to five evaluators ([NN/g, 1994](https://www.nngroup.com/articles/how-to-conduct-a-heuristic-evaluation/theory-heuristic-evaluations/)) **[read]**.
- They should work independently, for one to two hours, and the method "cannot replace user
  research" ([NN/g, 2023](https://www.nngroup.com/articles/how-to-conduct-a-heuristic-evaluation/)) **[read]**.
- **Reviewers agree poorly.** Across 11 studies, average agreement between any two evaluators ran
  from 5% to 65%, whichever of three methods they used (Hertzum and Jacobsen,
  [abstract quoted here](https://lists.w3.org/Archives/Public/w3c-wai-gl/2005AprJun/0292.html)) **[second-hand]**.
  A later count of 33 studies puts the median at 27%, from 4% to 75%
  ([MeasuringU](https://measuringu.com/evaluator-effect/)) **[second-hand: search extract]**.
- With 17 professional teams on one hotel site, 205 of 340 problems (60%) were reported by one team
  only, and nine by more than half
  ([Molich and Dumas, CUE-4](https://doi.org/10.1080/01449290600959062)) **[second-hand: search extract]**.
  Expert review and user testing found mostly the same issues
  ([Dscout on the CUE studies](https://dscout.com/people-nerds/cue-studies)) **[second-hand]**.

**Catches:** inconsistency, missing feedback, unclear words, needless steps. **Misses:** what only a
real task shows, and anything the reviewer is used to. **Cost:** one to two hours a reviewer; too
much per change. **Can we run it?** Yes, before a release. One maintainer is one evaluator, so
expect about a third of the problems. A finding seen by one reviewer is normal, not weak. **[mine]**

## 2. Task trials with people

- Nielsen's model says 5 users find 85% of problems, if each finds 31%, and advises several small
  rounds over one large one. It holds only for users who use the product in similar ways
  ([NN/g, 2000](https://www.nngroup.com/articles/why-you-only-need-to-test-with-5-users/)) **[read]**.
- **Five is a gamble on one round.** In a test with 60 users, random sets of 5 found between 55% and
  99% of the problems. The worst set of 10 found 80%, of 20, 95%
  ([Faulkner, 2003, abstract](https://pubmed.ncbi.nlm.nih.gov/14587545/)) **[read]**.
- A five-second test (show a screen briefly, ask what was seen) tests the first impression only, and
  is a poor fit for screens with several purposes
  ([Smashing Magazine](https://smashingmagazine.com/2023/12/five-second-testing-case-study)) **[second-hand: search extract]**.
  I found no validated number of people for it.

**Catches:** where people get stuck, what they never notice, wrong mental models. **Misses:** rare
states, slow annoyance over weeks, and preference: a few people cannot settle "nicer". **Cost:**
about a day a round for three to five people, with finding them the hard part **[mine]**. **Can we
run it?** Only the maintainer can, a few times a year. Agents can write the script, prepare the
sample project and sort the notes.

## 3. Standard questionnaires

- SUS is ten statements giving 0 to 100. Websites averaged 68, which is an average and not a pass
  mark ([Bentley University](https://www.bentley.edu/centers/user-experience-center/what-every-client-should-know-about-sus-scores)) **[second-hand: search extract]**.
- UMUX-LITE is two statements, on whether it meets the person's needs and is easy to use. It
  correlated with SUS at .81
  ([Lewis, Utesch and Maher, 2013](https://ccy05327.github.io/SDD/08-PDF/UMUX-LITE%20-%20when%20there's%20no%20time%20for%20the%20SUS.pdf)) **[second-hand: search extract]**.

**Catches:** a large change in how usable people feel it is. **Misses:** why, and calm itself: neither
asks about it. With five answers a score moves by chance, so it cannot compare two releases
**[mine]**. **Cost:** a minute a person. **Can we run it?** Yes, as the last question of a trial. It is
not worth a feature of its own now. Never let a model fill one in ([section 5](#5-language-models-as-reviewers-or-trial-users)).

## 4. Clutter measured from a picture or a page

**For:**

- A model of visual complexity explained 65% of the variance in people's mean complexity ratings,
  and complexity, colourfulness and demographics explained 48% of the variance in appeal: 450
  websites, 548 volunteers, seen for half a second
  ([Reinecke et al., 2013](https://www.eecs.harvard.edu/~kgajos/papers/2013/reinecke13aesthetics.pdf)) **[read]**.
- Feature Congestion predicted perceived clutter of website screenshots, with 29 participants
  ([Lafleur and Rummel, 2011, abstract](https://dl.gi.de/items/31ca8c7a-db95-43df-ad68-03d5e548fad2)) **[read; no effect size given]**.
- The original clutter paper says its three measures correlate well with search performance in
  complex images ([Rosenholtz et al., 2007, abstract](https://pubmed.ncbi.nlm.nih.gov/18217832/)) **[read]**.

**Against:**

- On 640 charts rated by 318 people, Feature Congestion hardly tracked perceived complexity
  (r = 0.007, or 0.211 without one outlier), and Subband Entropy reached 0.185. The authors conclude
  that these measures cannot estimate it
  ([Ellemose and Elmqvist, 2025](https://arxiv.org/html/2512.05536v1)) **[read]**.
- These studies used websites and charts. purlis is mostly text and terminal, where a picture
  measure would mostly score the chat's own output **[mine]**.

[Aalto Interface Metrics](https://acris.aalto.fi/ws/portalfiles/portal/30261274/ELEC_oulasvirta_et_al_2018_002_.pdf)
is an open-source service with 17 such metrics and a note on the evidence for each **[read]**. Use the
code locally if at all: its web service takes the design you send it.

**The better fit is counting from the page [mine].** In a fixed scene, with the terminal left out,
count: visible controls, badges and counts, distinct text sizes and weights, distinct colours,
accent-coloured items, borders, and moving things. A count is exact, says what changed ("the sidebar
gained four controls"), and needs no validation as a score because it claims to be none. The number
does not mean "calm". A rise is a prompt to give a reason.

**Catches:** slow growth that no single change shows. **Misses:** bad grouping, poor alignment, wrong
emphasis: a tidy and a messy window can have equal counts. **Cost:** seconds a change, once the
scenes exist. **Can we run it?** Yes, agents fully.

## 5. Language models as reviewers or trial users

### As reviewers

| Study | Size | Result |
| --- | --- | --- |
| [GPT-4o against experts](https://arxiv.org/html/2506.16345v1) **[read]** | one system, 20 screenshots, 3 experts, 66 expert issues | found 21.2% of the experts' issues; 27 of its 111 reports were false and 43 were duplicates; some issues "did not exist" |
| [Two models against inspectors](https://arxiv.org/html/2510.17056v1) **[read]** | one prototype, 16 screenshots, 4 inspectors | precision .82 to .83 against .92; recall .41 to .43 against .57. **Inspectors with Gemini reached recall .84** |
| [GPT-4 on interface mock-ups](https://arxiv.org/html/2403.13139v1) **[read]** | 51 screens rated by 3 designers; 12 screens, 12 experts | precision .60 against .83 for one person, recall .38 against .34; missed whole-screen problems; worse in later rounds (39% accurate, from 52%) |
| [GPT-4o repeated on 30 sites' code](https://arxiv.org/html/2512.04262v1) **[read]** | 3 runs each, no human check | runs agreed moderately (Cohen's kappa about .5); same severity 56% of the time; "does not imply correctness" |

**Seeing differences.** On 4,400 pairs of web screenshots, the best of 13 models found 40.7% of real
single-property changes, and under 23% of the hard ones. Claude Opus 4.7 found 31.2% and raised a
false alarm on 0.4% of identical pairs
([DiffSpot, 2026](https://arxiv.org/html/2605.29615)) **[read]**. So a model that says "nothing
changed" has told us little, and one that names a change is usually worth a look **[mine]**.

**Judging which looks better.**

- On nine perceptions of interfaces, with 500 participants, models matched people's pairwise choice
  about 60% of the time, and 47% to 52% on ease of use, where chance is 50%. They did well only where
  the gap between the two was large ([MLLM as a UI Judge, 2025](https://arxiv.org/html/2510.08783v1)) **[read]**.
- On 300 A/B-tested pairs, models mostly picked whichever was shown second. GPT-4o was right in both
  orders 30% of the time, where chance is 25%
  ([WiserUI-Bench](https://arxiv.org/html/2505.05026v3)) **[read]**.
- **Trained designers disagree too:** 20 designers over 600 pairs agreed 62% of the time
  (Krippendorff's alpha .25) ([DesignPref, 2025](https://arxiv.org/html/2511.20513v1)) **[read]**.
  So there is no agreed "better" to teach a model.

**In favour:** in the chart study above, a small model's complexity ratings came close to people's
where the picture measures failed, and it repeated itself well
([Ellemose and Elmqvist](https://arxiv.org/html/2512.05536v1)) **[read]**. Its ratings still differed
from people's by a significant margin.

### As trial users

- **What they prefer:** over 29 preference tests with 2,073 people, simulated answers differed
  significantly from real ones in 44% of tasks. "LLMs should be avoided as a source of attitudinal
  feedback" ([Kuric et al., 2026](https://arxiv.org/html/2605.18311)) **[read]**.
- **Where they click:** over 12 studies with 3,431 people, clicks differed in 53% of tasks, though the
  most-clicked place matched in 71% ([Kuric et al., 2026](https://arxiv.org/html/2605.18302)) **[read]**.
  Both are preprints, by authors partly tied to a company that sells user testing.
- **Where they get stuck:** models completed 97% to 100% of tasks where people completed 88%, and all
  their runs together hit 3 failure points where 10 people hit 10. Asked to rate each screen for
  confusion with the walk so far in view, though, their flags did predict people's
  ([Synthetic cognitive walkthrough](https://arxiv.org/html/2512.03568v1)) **[read; 10 people, 2 phone apps]**.
- NN/g's own comparison: "Synthetic users seem to care about everything", and claim successes real
  users do not have ([NN/g, 2024](https://www.nngroup.com/articles/synthetic-users/)) **[read]**.

### What this means here [mine]

- An agent finishing a task proves the task can be done. It never proves it is easy.
- **Never a gate.** Model findings are candidates. Each names a scene, an element and a principle, and
  a second session tries to refute it against the running window before it is filed.
- Never ask "is this calm?" or "which is nicer?". Ask narrow things that can be checked: "list every
  element that uses the accent", "what does this icon do?", "which two rows are aligned differently?".
- If two pictures must be compared, ask in both orders and drop answers that flip.
- **Measure the reviewer.** Plant known flaws in a scene (a wrong gap, a second primary button, a
  vague label) and record how many it finds. Without that, a clean report means nothing.
- The agents that build the UI share the reviewer's blind spots. A second session of the same model is
  not an independent evaluator.

**Catches:** missing labels, unclear words, inconsistent patterns, dead ends. **Misses:** most fine
visual flaws, whole-screen balance, boredom and irritation. **Cost:** one agent session a run, plus the
reading; false reports are the real cost. **Can we run it?** Yes, nightly or weekly, not on each change.

## 6. Whole-window screenshots without constant false alarms

What the makers do:

- Playwright's check waits until two screenshots in a row are the same before it compares
  (its own type documentation, in the installed `playwright` package) **[read]**.
- Chromatic compares by colour distance with a default threshold of .063 and ignores antialiased
  pixels ([docs](https://www.chromatic.com/docs/threshold/)). An ignored element still fails the
  picture when its size changes ([docs](https://www.chromatic.com/docs/ignoring-elements/)) **[read]**.
  purlis already uses the same kind of comparison, at a stricter 0.035.
- Canva used fixed "random" content, never drew pictures locally, and pictured only the components a
  change affects, partly because of the burden of reviewing them
  ([Canva, 2018](https://canva.dev/blog/engineering/why-we-left-manual-ui-testing-behind)) **[read]**.
- Subito pictures only its most important whole pages, hides or masks what varies, and adds a picture
  when an incident would have been caught by one
  ([Subito, 2025](https://dev.to/subito/how-we-catch-ui-bugs-early-with-visual-regression-testing-and-playwright-5h2a)) **[read]**.

I found no team that published its false-alarm rate.

For purlis **[mine]**: draw the window as **scenes**: about ten stories of the assembled shell with made-up
data, in the pinned image, with the clock pinned and motion settled, and a still stand-in for the
terminal. This reuses the existing gate, its baselines and its review. Three limits matter:

- **Few pictures.** A story now takes 24. Ten scenes in every cell would add 240, and each would change
  with every component change. Picture scenes in two cells only (Purlis dark and light, comfortable),
  so 40 pictures. Narrowing one story's cells is not possible today: `pictured.json` is for all
  stories, so this needs a small change.
- **A scene is not the app.** It misses native title bars, real fonts and real data. The real window
  needs its own pictures, kept as evidence and not compared pixel by pixel.
- **A picture that always changes is approved without looking.** If scenes fail on most UI changes, cut
  the number of scenes before loosening the threshold.

**Catches:** a component change that spoils a surface nobody opened. **Misses:** a window that was noisy
from the start: a baseline protects whatever it is given. So approve the scenes only after the new
look is. **Cost:** some minutes of CI spread over the shards, and a person's look at each changed picture.
**Can we run it?** Yes.

## 7. Layout jumps and responsiveness in CI

- Layout shift is scored by the browser; 0.1 or less is good for a web page. Shifts within 500 ms of a
  click or key press are flagged so they can be left out, and `transform` moves do not count
  ([web.dev](https://web.dev/articles/cls)) **[read]**.
- **Safari does not support it** ([caniuse](https://caniuse.com/mdn-api_layoutshift)) **[second-hand: search
  extract]**, so it cannot run in the engine purlis uses on macOS.
- Interaction to Next Paint is good at 200 ms or less. It covers clicks, taps and keys up to the next
  paint, and not work that arrives later ([web.dev](https://web.dev/articles/inp)) **[read]**. Safari
  26.2 added the Event Timing API it needs
  ([WebKit, 2025](https://webkit.org/blog/17640/webkit-features-for-safari-26-2/)) **[read]**.
- 0.1 s feels instant and 1 s keeps the flow of thought
  ([NN/g](https://www.nngroup.com/articles/response-times-3-important-limits/)) **[read]**. The spec's
  100 ms for a switch and 50 ms for a keystroke are already stricter than the web's 200 ms. Keep them.

For purlis **[mine]**, the web's score is the wrong rule: it forgives the jumps after a click, which are
the ones felt in an app. Check it directly instead. In a scene, note where the fixed landmarks are
(sidebar rows, tab strip, composer, the row under the pointer), do one thing that should not move them
(a badge appears, a chat finishes, a notice arrives), and fail if any moved by a pixel at any frame.
This works in both engines and is exact. Use the browser's score in Chromium as a second, wider net
that counts the shifts after input as well.

**Catches:** rows that hop, late content pushing the page, slow answers. **Misses:** motion that is merely
unpleasant, and anything not acted out. **Cost:** seconds a scene. **Can we run it?** Yes. Timings
belong on the benchmark Mac after merge, as ADR 0086 has it; shared runners are too noisy.

## 8. What strong teams do

- Linear: each engineer finds and fixes one small flaw a week, most in under 30 minutes, and shows it.
  Over two years that made more than 1,000 fixes. The habit began when a group could not see an
  inconsistent hover fade, and each person then noticed different flaws
  ([Quality Wednesdays, 2025](https://linear.app/now/quality-wednesdays)) **[read]**.
- For its 2026 refresh Linear describes one-click old and new comparison behind a flag, and adjusting
  "until things felt right". It names no measure of calm
  ([Linear, 2026](https://linear.app/now/behind-the-latest-design-refresh)) **[read]**.
- WorkOS collects "UI nits" in one place, has agents fix the confident ones, and a person approves each.
  It reports almost 100 closed a month, from 100 in its first five months, and gives no figure for how
  often agents are wrong
  ([WorkOS, 2026](https://workos.com/blog/autonomous-ui-quality-program)) **[read]**.

The lesson: the bar we were given is held by trained people looking often, helped by quick comparison
and a cheap way to fix small things, and not by a metric **[mine]**.

## Proposal

All limits and times here are mine, to be adjusted after a month of use.

### On every change that touches the window

| Check | Fails the change? | Cost | Blind spot |
| --- | --- | --- | --- |
| **Scene pictures:** about ten whole-window scenes, two cells, two browsers | yes, until the new picture is reviewed | about 40 pictures; some CI minutes; a look at each changed one | a poor window stays poor; no native chrome or real data |
| **Landmarks hold still:** scripted events in the scenes; nothing fixed moves | yes | seconds a scene | only the events acted out |
| **Scene census:** counts of controls, badges, text sizes, colours, accents, borders | only when a count rises with no reason given in the change | seconds; one sentence when it rises | grouping, alignment, emphasis; can be gamed by hiding things |
| **What runs today:** stories, axe, copy and token rules | yes | none added | one component at a time |

The census starts as a report for a month, to learn whether its rises match anything a person minds.
If they do not, drop it.

### Nightly, on main

| Check | Result | Cost | Blind spot |
| --- | --- | --- | --- |
| **Real-window album:** pictures from the built app in the states the axe spec already visits | evidence, last night beside the last stable; never a failure | a few minutes on a run that exists | nobody may look, so the release step uses it |
| **Speed rows** on the benchmark Mac (exists) | a regression is filed | none added | only the paths measured |
| **Agent review, weekly rather than nightly:** narrow questions over the album, one task walked with a confusion note per screen, planted flaws, and a second session to refute | at most five surviving findings, on one issue | two agent sessions a week, and about ten minutes' reading | misses most fine flaws; same model as the builders; says nothing about liking |

Stop the agent review if under half of its findings are accepted over a month.

### By the maintainer, before a stable release

| Step | Time | Blind spot |
| --- | --- | --- |
| **Album, side by side** with the last stable: for each scene, what do I see first, and is it what needs me? What could go? | 15 min | used to the window; one evaluator finds about a third |
| **Three real tasks** in the release build on a sample project, one by keyboard only, one with several chats running; note each hesitation | 30 min | knows where everything is |
| **Fix or file:** small flaws go on one list, worked weekly in small batches | 10 min | |
| **A few times a year, and after any large redesign:** three to five people who did not build it, the same three tasks, thinking aloud, then UMUX-LITE and "what felt noisy?" | about a day | first use only; five people may miss up to 45% of the problems |

That is about an hour a release. The last row is the only one that can show the window is clear to
someone else, so if time is short, keep it and drop the agent review.

### Order

1. The scenes, since pictures, landmarks and census all stand on them. Baselines wait for the approved look.
2. Landmarks, then the census as a report.
3. The album and the release walk, which can start with today's window as the "before".
4. The agent review, with planted flaws from its first run.

## What would change this answer

- A study of current models on dense desktop interfaces with recall near a human group's.
- A clutter measure tested on application windows, with an effect size.
- Scene pictures that fail on most UI changes: then fewer scenes, or after merge as Subito does.

## Gaps

- **Not opened:** MeasuringU, the University of Copenhagen, ACM (all refused automated reading), Playwright's website,
  and Aalto's site and code. Figures from them are marked second-hand, or left out.
- **No sample size** was found for the SUS average or for UMUX-LITE's correlation.
- **Hertzum and Jacobsen** appears as both a 2001 and a 2003 paper with one title. The quoted abstract is
  given as 2003.
- **The repeated-runs study** (2512.04262) reports two agreement measures on the same data that do not fit
  together (.50 and about 0), so treat its figures with care.
- **No first-hand source** gave a false-alarm rate for whole-page screenshots, or the accuracy of agents
  fixing interface flaws.
- **Not tested here:** nothing was built or run for this note. The scene, landmark and census ideas are
  designs, and their CI cost is an estimate.
