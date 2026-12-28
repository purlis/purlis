# How the calmest desktop tools decide what is visible

Research for [#10910](https://github.com/purlis/purlis/issues/10910), part of the map
[#10887](https://github.com/purlis/purlis/issues/10887). Read on 2026-12-29.

**How to read this.** A linked claim comes from the linked page, which is the maker's own. Text in
quotation marks is verbatim. **[Inference]** marks my own reading. **[Extract]** marks a maker's page
that refused a direct read or came back empty, so that only a search engine's extract of it was seen.
No product was opened for this: every claim is about what the makers write, not what I saw on screen.
What could not be read is listed under [Gaps](#gaps).

## The answer

1. **The tools share one rule: rank by the task, then make everything below the top rank quieter
   before hiding it.** Linear puts it as "Don’t compete for attention you haven’t earned", and says
   the parts for "orientation and navigation should recede"
   ([Linear, 2026](https://linear.app/now/behind-the-latest-design-refresh)).
2. **Navigation is dimmed, not hidden.** Apple says "Avoid hiding the sidebar by default"
   ([HIG, Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars)). In
   Nielsen Norman Group's study, desktop users used hidden navigation in 27% of cases and visible
   navigation in 48%, and were at least 39% slower with it hidden
   ([NN/g, 2016](https://www.nngroup.com/articles/hamburger-menus/)). That study was of websites.
3. **Actions, details and rare tools are what gets hidden**, and always with a second, visible way in.
4. **A count means "this many things wait for you".** The tools disagree about counts that only
   describe, such as changed files. The quieter ones turn them off.
5. **One event gets one signal, as strong as what it asks of the person.**

## What the tools show and hide

### Sidebars

| Source | Shown | Quiet or hidden | The rule it gives |
|---|---|---|---|
| [Linear, 2026](https://linear.app/now/behind-the-latest-design-refresh) | The whole sidebar | "a few notches dimmer"; fewer and smaller icons; no coloured backgrounds on team icons | The work area takes precedence |
| [Linear, 2024](https://linear.app/changelog/2024-12-18-personalized-sidebar) | What the person keeps | Rarely used items go "behind a _More_ menu" | The person reorders and hides, and picks "a count or dot" for unread |
| [Apple](https://developer.apple.com/design/human-interface-guidelines/sidebars) | The sidebar, by default | Deeper levels, in a content list beside it | "no more than two levels of hierarchy"; nothing critical at the bottom |
| [Fluent Nav](https://fluent2.microsoft.design/components/web/react/core/nav/usage) | Labels with icons, 260 px wide | Secondary actions, until hover | No icon-only layout; it "only supports one level of nesting" |
| [Windows NavigationView](https://learn.microsoft.com/en-us/windows/apps/design/controls/navigationview) | Expanded from 1008 px | Icons only from 641 to 1007 px; a menu button at 640 px or less | The width of the window decides |
| [VS Code](https://code.visualstudio.com/api/ux-guidelines/sidebars) | One container of views at a time | Other views, behind `...` | "3-5 is a comfortable max" for views |
| [JetBrains](https://plugins.jetbrains.com/docs/intellij/tool-window.html) | Tool windows "likely to be used for all projects" | The rest, under "More tool windows"; no button at all where the tool cannot apply | Use across all projects |
| Things ([Slim Mode](https://culturedcode.com/things/support/articles/3238254/), [lists](https://culturedcode.com/things/support/articles/4001304/)) | Areas and active projects | Projects not started or put off "disappear from the sidebar" until their date | What cannot be acted on now is not listed |
| Arc [[Extract]](https://start.arc.net/cure-tab-overload) | Pinned tabs, and tabs used lately | Tabs untouched for 12 hours go to an archive | Time since last use |

Things and Arc remove *content* by age or readiness. The others remove *tools* by how often they are
used. **[Inference]** Those are separate rules, and purlis needs both: one for chats and branches, one
for views and buttons.

### Panel headers and toolbars

- JetBrains shows a tool window's header icons "only when you hover over a tool window or when a tool
  window is in focus", with a setting to always show them
  ([Tool windows](https://www.jetbrains.com/help/idea/tool-windows.html)).
- JetBrains gives the only numeric test I found for a toolbar place: frequent use is "more than 5% of
  this feature's users"; check after 3 to 4 weeks and consider removing what falls below
  ([Toolbar](https://plugins.jetbrains.com/docs/intellij/toolbar.html)).
- Apple: at most three groups, one primary action on the trailing side, and every toolbar item also in
  the menu bar ([HIG, Toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars)).
- Linear puts the same actions in the same place on every header, because they had drifted
  ([2026](https://linear.app/now/behind-the-latest-design-refresh)).
- VS Code lets a person hide any toolbar action. It moves to the `...` menu and does not vanish
  ([Custom layout](https://code.visualstudio.com/docs/configure/custom-layout)).
- On lines: "Structure should be felt not seen". Linear's dividers "had quietly proliferated", and it
  softened them ([2026](https://linear.app/now/behind-the-latest-design-refresh)).

### Tree rows and their marks

- **Zed uses one mark for each fact.** By default a changed file's name is tinted (`git_status: true`).
  The letter (`git_status_indicator`) and the error counts (`diagnostic_badges`) are off
  ([Project panel](https://zed.dev/docs/project-panel),
  [settings](https://zed.dev/docs/reference/all-settings)).
- **VS Code uses two**: "a different color and with a badge", each of which can be turned off
  ([1.18](https://code.visualstudio.com/updates/v1_18)).
- Both fold a folder that holds only one folder into a single row by default
  ([VS Code 1.41](https://code.visualstudio.com/updates/v1_41),
  [Zed](https://zed.dev/docs/reference/all-settings) `auto_fold_dirs`).
- Row actions: Fluent allows "one or two at the most", shown on hover in the badge's place, and "also
  available by a more visible method"
  ([Tree](https://fluent2.microsoft.design/components/web/react/core/tree/usage)). VS Code allows
  three ([Views](https://code.visualstudio.com/api/ux-guidelines/views)).
- Apple keeps what the person opened or closed: "Retain people’s expansion choices"
  ([HIG, Outline views](https://developer.apple.com/design/human-interface-guidelines/outline-views)).
- Fluent wraps a long name by default, and shows a cut one in full in a tooltip
  ([Tree](https://fluent2.microsoft.design/components/web/react/core/tree/usage)). Apple suggests an
  ellipsis in the middle
  ([HIG, Lists and tables](https://developer.apple.com/design/human-interface-guidelines/lists-and-tables)).

### Counts and badges

- Apple, about app icons: "Use a badge only to show people how many unread notifications they have"
  ([HIG, Notifications](https://developer.apple.com/design/human-interface-guidelines/notifications)).
- Windows: a badge is for what is "dismissible and non-permanent", never for a critical error, and one
  navigation should not mix kinds of badge
  ([InfoBadge](https://learn.microsoft.com/en-us/windows/apps/design/controls/info-badge)).
- JetBrains: a dot when a tool window's content changes, and the icon itself never changes
  ([Tool window](https://plugins.jetbrains.com/docs/intellij/tool-window.html)).
- Material: a small dot for an update, a number for an amount, at most four characters with the "+"
  [[Extract]](https://m3.material.io/components/badges/guidelines).
- Zed's counts of uncommitted changes and of open terminals are both off by default
  ([settings](https://zed.dev/docs/reference/all-settings)). VS Code shows its count of changed files
  ([Source control](https://code.visualstudio.com/docs/sourcecontrol/staging-commits)).

### Side and bottom panes

- VS Code says the bottom panel is not for views "meant to be always visible since users often
  minimize the Panel" ([Panel](https://code.visualstudio.com/api/ux-guidelines/panel)). Apple warns
  against controls or critical information at the bottom of a window
  ([HIG, Layout](https://developer.apple.com/design/human-interface-guidelines/layout)).
- Zed's terminal and git panels start closed, and its project panel starts open
  ([settings](https://zed.dev/docs/reference/all-settings)).
- VS Code opens its secondary side bar, which holds Chat, the first time a folder is opened
  ([Custom layout](https://code.visualstudio.com/docs/configure/custom-layout)), and then reopens as
  it was closed ([User interface](https://code.visualstudio.com/docs/getstarted/userinterface)).
- Apple asks for "multiple ways to reveal hidden panes"
  ([HIG, Split views](https://developer.apple.com/design/human-interface-guidelines/split-views)).
- Raycast went the other way for actions. They had been "hidden behind a small button" that new users
  missed, so it put them, with their shortcuts, in one bar at the bottom
  ([2022](https://www.raycast.com/blog/a-fresh-look-and-feel)).

### Notifications and their one signal

| What it asks of the person | JetBrains | Apple | Fluent and Windows |
|---|---|---|---|
| An answer now | [Alert](https://plugins.jetbrains.com/docs/intellij/notification-types.html) | [Time Sensitive](https://developer.apple.com/design/human-interface-guidelines/managing-notifications), only for now or within an hour | A dialog **[Inference]** |
| An answer, not now | Banner in the part it is about, else a balloon that stays | Active, the default | [Message bar](https://fluent2.microsoft.design/components/web/react/core/messagebar/usage) with a button or link |
| Nothing | [Balloon for 10 seconds](https://plugins.jetbrains.com/docs/intellij/balloon.html), then the list | Passive | [Toast for 7 seconds](https://fluent2.microsoft.design/components/web/react/core/toast/usage), at most four |

- VS Code: "Show one notification at a time", and progress goes to the status bar first
  ([Notifications](https://code.visualstudio.com/api/ux-guidelines/notifications)).
- Linear opens its inbox on Priority, apart from "other updates"
  ([Inbox](https://linear.app/docs/inbox)).
- JetBrains gives its list one dot: blue for ordinary events, red for errors and important suggestions
  ([Notifications](https://www.jetbrains.com/help/idea/notifications.html)).
- Zed notifies about an agent only when its status is not visible in the active window
  ([Agent panel](https://zed.dev/docs/ai/agent-panel)). Its sound is off by default
  ([settings](https://zed.dev/docs/reference/all-settings)).
- Too quiet also costs. NN/g saw a person wait five minutes after missing an error that faded after
  five seconds ([2024](https://www.nngroup.com/articles/indicators-validations-notifications/)).

### Settings pages

- Fewer, with good defaults: Apple says "Minimize the number of settings you offer"
  ([HIG, Settings](https://developer.apple.com/design/human-interface-guidelines/settings)). Windows
  says "a maximum of four or five", with expanders one level deep
  ([App settings](https://learn.microsoft.com/en-us/windows/apps/design/app-settings/guidelines-for-app-settings)).
  **[Inference]** That number suits a small app and not a workbench. The one-level limit does carry over.
- Options for a view belong in that view, not in Settings, and Settings reopens on the last pane
  ([HIG, Settings](https://developer.apple.com/design/human-interface-guidelines/settings)).
- VS Code opens on "Commonly Used", marks a changed setting with a coloured bar, and leaves advanced
  settings out of search unless asked
  ([Settings](https://code.visualstudio.com/docs/configure/settings)).
- Windows shows a setting that does not apply as disabled, with the reason, and does not remove it
  ([App settings](https://learn.microsoft.com/en-us/windows/apps/design/app-settings/guidelines-for-app-settings)).

## The numbers in one place

| What | Number | Source |
|---|---|---|
| Levels in a sidebar | 2 | [Apple](https://developer.apple.com/design/human-interface-guidelines/sidebars) |
| Levels of disclosure before people get lost | 2 | [NN/g](https://www.nngroup.com/articles/progressive-disclosure/) |
| Views in one side | 3 to 5 | [VS Code](https://code.visualstudio.com/api/ux-guidelines/sidebars) |
| Groups in a toolbar | 3 | [Apple](https://developer.apple.com/design/human-interface-guidelines/toolbars) |
| Use that earns a toolbar place | over 5% of the feature's users | [JetBrains](https://plugins.jetbrains.com/docs/intellij/toolbar.html) |
| Actions on a row | 1 to 2, or 3 | [Fluent](https://fluent2.microsoft.design/components/web/react/core/tree/usage), [VS Code](https://code.visualstudio.com/api/ux-guidelines/views) |
| Actions on a message | 2 | [JetBrains](https://plugins.jetbrains.com/docs/intellij/balloon.html) |
| Time a message stays when nothing is asked | 7 s, or 10 s | [Fluent](https://fluent2.microsoft.design/components/web/react/core/toast/usage), [JetBrains](https://plugins.jetbrains.com/docs/intellij/balloon.html) |
| Wait before showing on hover | 0.3 to 0.5 s | [NN/g](https://www.nngroup.com/articles/timing-exposing-content/) |
| Smallest target | 24 × 24 CSS px, or enough space around it | [WCAG 2.2, 2.5.8](https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum.html) |

The hover figures are NN/g's for content on web pages. **[Inference]** They suit a card or a menu. A
row's own actions should appear at once.

## Where good tools disagree

1. **Icons without words.** JetBrains shows bare icons and names on hover, with names as an option
   ([New UI](https://www.jetbrains.com/help/idea/new-ui.html)). NN/g says labels "should be visible at
   all times" ([2014](https://www.nngroup.com/articles/icon-usability/)), and Fluent's Nav has no
   icon-only form.
2. **Actions on hover.** JetBrains and Fluent hide them until hover. Raycast found hidden actions were
   missed. The pages I read from Apple say nothing on it. **[Inference]** Hover is safe for a second
   way to do something, and not for the only way.
3. **Counts that only describe.** VS Code shows changed files as a number; Zed does not.
4. **One mark or two on a changed file.** Zed tints; VS Code tints and adds a letter. **[Inference]**
   purlis cannot copy Zed's default as it stands: WCAG says a state known only by which colour it is
   needs another visual mark, whatever the contrast
   ([1.4.1](https://www.w3.org/WAI/WCAG22/Understanding/use-of-color.html)).
5. **Quiet and errors.** VS Code's docs say its global Do Not Disturb also hides errors
   ([User interface](https://code.visualstudio.com/docs/getstarted/userinterface)). Its
   [1.69 notes](https://code.visualstudio.com/updates/v1_69) said it hid "all
   non-error notification popups", so the rule has moved.
6. **How dense.** Linear kept "that rich density of information" and lowered contrast. JetBrains made
   the interface roomier and offers Compact Mode as an option.

## What calm cost the tools that tried it

- **Arc: novelty nobody used.** Its makers called it a "novelty tax". Only 5.52% of daily users used
  more than one Space regularly, and 0.4% used Calendar Preview on Hover
  ([letter, 2025](https://browsercompany.substack.com/p/letter-to-arc-members-2025)). Arc stopped
  working on 22 December 2026 ([arc.net](https://arc.net/)).
- **JetBrains: a long road back.** When its new interface became the default, it reported 87% adoption,
  negative feedback, over 2,000 fixes, and that it had added a compact mode and an option for tool
  window names [[Extract]](https://blog.jetbrains.com/blog/2024/07/08/the-new-ui-becomes-the-default-in-2024-2/).
  Later it explained how to bring back tool windows that were no longer shown
  [[Extract]](https://blog.jetbrains.com/idea/2024/10/bridging-the-gap-between-the-classic-and-new-uis/).
  The classic interface remains as a plugin ([New UI](https://www.jetbrains.com/help/idea/new-ui.html)).
- **NN/g on over-hiding:** if people cannot find an element, "those elements do not exist"
  ([2021](https://www.nngroup.com/articles/aesthetic-minimalist-design/)).

## What would make purlis feel like a copy

All **[Inference]**, from the makers' descriptions above.

- **Linear:** warm, low-saturation grey with almost no hue, a dimmed sidebar *and* compact rounded tabs
  *and* small redrawn icons together. Take the ranking. Keep the brand colours, IBM Plex and lavender.
- **Raycast:** one bar at the bottom with the primary action and its shortcut, over a search-first window.
- **Arc:** tabs stacked in a coloured sidebar, with spaces and automatic archiving under that name.
- **Things:** the yellow star for Today, and progress pies beside projects.
- **JetBrains:** panels as separate rounded islands around the editor. I know the Islands theme only by
  name, so check this one against the product.

What is purlis's own is what these tools do not have to show: many agents, and which of them wait for
the person. The strongest mark in the window should be that one. Lavender can carry selection and focus,
and "needs you" can stay a different colour, so that neither weakens the other.

## Rules purlis could adopt

Each is a proposal for the map's later tickets. "Today" is from purlis's own documents and not from the
running app.

**R1. Give every element a rank: needs you, working on, finding your way, reference. Only the first two
may use full contrast, colour or weight.**
- *Evidence:* [Linear's ranking](https://linear.app/now/behind-the-latest-design-refresh);
  [NN/g](https://www.nngroup.com/articles/aesthetic-minimalist-design/): each extra unit "competes with
  the relevant units".
- *Cost:* every surface must be ranked, and quieter text still has to reach 4.5:1. Custom themes need a
  token for each rank, or they will flatten it.

**R2. Dim navigation; never hide it by default.** Both sides stay reachable by their bars, and a side
the person puts away comes back by icon, key and palette.
- *Evidence:* [Apple](https://developer.apple.com/design/human-interface-guidelines/sidebars);
  [NN/g's 27% against 48%](https://www.nngroup.com/articles/hamburger-menus/).
- *Cost:* the window is less empty than a prototype would like. Today's activity bars already fit this
  ([ADR 0038, 2026-10-10](../adr/0038/2026-10-10-02-each-side-has-an-activity-bar-and-shows-one-view.md)).

**R3. A number means "this many wait for you". Everything else gets a dot, or nothing.** Plain counts
(open todos, uncommitted files, open chats) move into the view they describe.
- *Evidence:* [Apple](https://developer.apple.com/design/human-interface-guidelines/notifications),
  [Windows](https://learn.microsoft.com/en-us/windows/apps/design/controls/info-badge) and
  [Zed's defaults](https://zed.dev/docs/reference/all-settings).
  [VS Code](https://code.visualstudio.com/docs/sourcecontrol/staging-commits) disagrees.
- *Cost:* it reverses the counts ADR 0038 put on Todos and Changes and the open-chats half of the count
  pill (`docs/design-system.md`, "A tab's marks"). It also narrows ADR 0121's count on the bell. People
  lose a glance at uncommitted work, so offer "show counts" as a choice.

**R4. One event, one signal, chosen by what it asks.** Answer now: the ✋ and one notification. Answer
later: a Notice in the part it is about. Nothing asked: a line in a list, with no pop-up.
- *Evidence:* [JetBrains' table](https://plugins.jetbrains.com/docs/intellij/notification-types.html),
  [Apple's levels](https://developer.apple.com/design/human-interface-guidelines/managing-notifications),
  [VS Code](https://code.visualstudio.com/api/ux-guidelines/notifications).
- *Cost:* small.
  [ADR 0121](../adr/0121-attention-what-waits-on-you-reaches-you-and-nothing-else-interrupts.md)
  proposes the same three levels, so this supports it. The work is removing the duplicates.

**R5. An error never fades by itself.** It stays where it happened until it is fixed or dismissed.
- *Evidence:* [NN/g's five-minute wait](https://www.nngroup.com/articles/indicators-validations-notifications/);
  [Fluent](https://fluent2.microsoft.design/components/web/react/core/messagebar/usage) brings an
  unresolved one back next session.
- *Cost:* standing errors pile up, so they need grouping: the worst on top, with "+N more".

**R6. A row carries its name, one state mark and at most one more fact.** The rest is in its card or
its view.
- *Evidence:* [Zed's defaults](https://zed.dev/docs/project-panel);
  [Fluent](https://fluent2.microsoft.design/components/web/react/core/badge/usage) keeps badge text to
  one or two words. The limit of one is **[Inference]**.
- *Cost:* some facts take a hover or a click. A changed file still needs its letter or another
  non-colour mark, for WCAG.

**R7. Row and header actions appear on hover, on keyboard focus and in the focused panel, at most two,
and each is also in the row's menu and the palette.** The one primary action never hides.
- *Evidence:* [JetBrains](https://www.jetbrains.com/help/idea/tool-windows.html),
  [Fluent](https://fluent2.microsoft.design/components/web/react/core/tree/usage), and
  [Raycast's reversal](https://www.raycast.com/blog/a-fresh-look-and-feel) as the warning.
- *Cost:* slower to discover. Space must be kept so that a row does not shift. Each target must meet
  24 × 24 px or its spacing exception. Touch needs another way in.

**R8. Two levels, everywhere.** Two in a list before a detail view takes over, and one fold inside a
settings page.
- *Evidence:* [Apple](https://developer.apple.com/design/human-interface-guidelines/sidebars),
  [NN/g](https://www.nngroup.com/articles/progressive-disclosure/),
  [Windows](https://learn.microsoft.com/en-us/windows/apps/design/app-settings/guidelines-for-app-settings).
- *Cost:* repo, branch and files is already deeper. A file tree has to be an exception, with
  single-child folders joined into one row.

**R9. A place must be earned.** A view or button is on the bar by default if most projects use it.
Otherwise it is under More, by name, and one step from being pinned. Never show one that cannot apply.
- *Evidence:* [JetBrains](https://plugins.jetbrains.com/docs/intellij/tool-window.html),
  [its 5% test](https://plugins.jetbrains.com/docs/intellij/toolbar.html),
  [Linear's More](https://linear.app/changelog/2024-12-18-personalized-sidebar),
  [VS Code's 3 to 5](https://code.visualstudio.com/api/ux-guidelines/sidebars).
- *Cost:* purlis would need use figures or a judgement to apply 5%. People used to an icon will look
  for it, as JetBrains' did.

**R10. What cannot be acted on now leaves the list by a rule the person can say aloud.** Finished chats
and merged branches fold into one named line; nothing that waits for the person ever does.
- *Evidence:* [Things](https://culturedcode.com/things/support/articles/4001304/), and
  Arc's 12 hours [[Extract]](https://start.arc.net/cure-tab-overload).
- *Cost:* "where did it go?". It needs search, an undo and one fixed place. Prefer state to time: Arc
  later let people lengthen its limit to 30 days
  [[Extract]](https://resources.arc.net/hc/en-us/articles/22513842649623-Arc-for-Windows-2023-2025-Release-Notes).

**R11. Separate with space first, then a change of ground, and a line last.** One soft line style.
- *Evidence:* [Linear](https://linear.app/now/behind-the-latest-design-refresh). The order is
  **[Inference]**.
- *Cost:* space takes height on a small window. High contrast and forced colours need the lines back.

**R12. Every panel header has one shape:** the title, then at most one primary action at the end, then
one menu, in the same places.
- *Evidence:* [Linear](https://linear.app/changelog/2026-03-12-ui-refresh),
  [Apple](https://developer.apple.com/design/human-interface-guidelines/toolbars).
- *Cost:* views with several controls today must choose. Extension panels must follow it too.

**R13. Settings opens on what people change, marks what they changed, and folds the rest once.** A
view's options live in that view. A setting that does not apply is shown disabled, with the reason.
- *Evidence:* [VS Code](https://code.visualstudio.com/docs/configure/settings),
  [Apple](https://developer.apple.com/design/human-interface-guidelines/settings),
  [Windows](https://learn.microsoft.com/en-us/windows/apps/design/app-settings/guidelines-for-app-settings).
- *Cost:* someone has to choose the common set, and Settings' search must also find what is folded.

**R14. Keep a way back for what is moved.** Ship each move with its new place named in the palette and
the changelog, and keep an option only where people ask for it.
- *Evidence:* JetBrains' experience above.
- *Cost:* some options for a while. Agree when each is removed, or they stay for good.

**If only three are taken:** R1, R3 and R4. **[Inference]** They remove the most marks without hiding
anything a person needs.

## Gaps

- **Refused or empty, so seen only as search extracts:** JetBrains' blog, Arc's help centre and its
  tab article, and Material 3. A person with a browser can read them.
- **Not found:** Cultured Code's 2017 design post (404), so nothing here gives its makers' reasons; an
  Apple rule for actions shown on hover or for counts on sidebar rows; Linear's default for count or
  dot, and any pixel or contrast values for its dimmer sidebar.
- **Not checked in the products:** Mail's and Finder's actual defaults, and whether VS Code's panel
  starts open. Zed's defaults are from its reference page, not its source file, which the network
  refused. Its pages disagree about where panels dock, so no claim here rests on that.
- **The strongest number is old.** NN/g's hidden-navigation study is from 2016 and tested websites with
  179 people, not a tool someone uses all day.
