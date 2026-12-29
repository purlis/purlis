# Audit: Settings, dialogs and forms

Resolves [#10894](https://github.com/purlis/purlis/issues/10894), part of the map
[#10887](https://github.com/purlis/purlis/issues/10887). It finds and ranks. It fixes nothing and
decides no design. The shell and side panels are #10895, and what a mark should mean is #10896.

Every name in the pictures is invented. File paths are under `app/src`; line numbers are those of
`3db9b50c96`.

## In short

**Why Settings looks ugly although it uses the shared controls.** The switches, selects, buttons,
badges and tables are the design system's own. What stands between them is not: status lines, notes,
lists, empty states, button rows and warnings are made again on each page.

Six patterns explain most of the findings:

1. **Explanation stands where the setting should be.** Every row has its help drawn at rest, often
   four to nine lines, under a page introduction and a line about files. The words outweigh the
   controls.
2. **Nothing is ranked.** A page title is 15 px, a row label 14 and a group heading 13, so a group is
   smaller than the rows it holds.
3. **Each page fills the gaps in its own way.** Five kinds of empty state, three kinds of fold, four
   looks for removing something, three form layouts.
4. **Settings is several things in one.** Settings, status pages, lists, logs and links all wear the
   same row, so a statement looks like a control that is missing.
5. **The file shows through.** Which file, which key and "not set" are on the surface, before what
   the setting does now.
6. **A layout meant for one place is used in another.** Dialogs opened from Settings break their
   labels, and tables at the smallest window turn into forms.

The first audit's patterns 1 (one fact at every level), 4 (each panel builds its own) and 5
(everything at rest) hold here too. Its pattern 3 (marks on corners) does not.

**The warnings on top of pages** have a plain answer, if the one meant is the one I found: it is not a
`Notice` at all. It is written by hand in `SettingsTab.tsx:742-767`, stands over
*every* page of a level, and is about one field that says the same again on its own row. See [Warnings](#warnings-on-top-of-pages).

The lowest scores: Accounts (25/48), Sandbox (26/48), Repos (22/42) and Network
(23/42).

![Sandbox](world-class-ui-audit-settings/sandbox.png)

## Scores

The 16 checks are those of the prototype's `AUDIT.md` (3 is best). Scene `busy`, dark, 1440 x 900,
Chromium. Checks 1, 2, 4, 5, 7, 12, 13 and 14 are counted by the prototype's own code; the others
are my judgement.

1 signals, 2 controls at rest, 3 said twice, 4 left edges, 5 spacing, 6 hierarchy, 7 text steps,
8 like its neighbours, 9 guessed presses, 10 answers a press, 11 motion, 12 cut words, 13 WCAG,
14 small targets, 15 keyboard, 16 copy.

| Page | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | Total |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Attention (You) | 3 | 2 | 2 | 2 | 1 | 0 | 0 | 0 | 3 | 3 | 3 | 3 | 3 | 2 | 1 | 2 | **30/48** |
| Accounts (You) | 3 | 2 | 2 | 1 | 1 | 0 | 0 | 0 | 2 | 1 | 3 | 3 | 3 | 2 | 1 | 1 | **25/48** |
| Pools (You) | 3 | 2 | 1 | 2 | 1 | 0 | 1 | 0 | 2 | 3 | 3 | 3 | 3 | 2 | 0 | 2 | **28/48** |
| Profiles (You) | 3 | 2 | 2 | 2 | 1 | 0 | 0 | 0 | 2 | 3 | 3 | 3 | 3 | 2 | 1 | 1 | **28/48** |
| General (Project) | 3 | 2 | 2 | 2 | 1 | 0 | 1 | 0 | 3 | 3 | 3 | 3 | 3 | 2 | 1 | 0 | **29/48** |
| Sandbox (Project) | 3 | 2 | 1 | 1 | 1 | 0 | 0 | 0 | 3 | 3 | 3 | 3 | 3 | 2 | 1 | 0 | **26/48** |
| Your level (Project) | 3 | 2 | 2 | 2 | 1 | 0 | 1 | 0 | 3 | 3 | 3 | 3 | 3 | 2 | 1 | 0 | **29/48** |
| Network (Project) | 3 | 2 | 1 | 2 | 1 | 0 | 1 | 0 | – | – | 3 | 3 | 3 | 2 | 1 | 1 | **23/42** |
| Dispatch (Project) | 3 | 2 | 2 | 2 | 1 | 0 | 0 | 0 | 3 | 3 | 3 | 3 | 3 | 2 | 1 | 0 | **28/48** |
| Repos (Workspace) | 3 | 3 | 1 | 2 | 1 | 0 | 0 | 0 | – | – | 3 | 3 | 3 | 2 | 0 | 1 | **22/42** |

A dash is a check that was not finished and is left out of the total: on Network two of the three
presses were made, on Repos only one could answer.

How to read it:

- **Settings scores too well on noise.** For this surface the list multiplies the limits of checks 1,
  2, 4 and 14 by four. Without that, check 4 would be 0 on every page scored (9 to 17 stray edges).
- **The totals sit close together** because the pages share one frame. The frame's own faults (check
  6, 7, 8 and 15) are in every row.
- Checks 12 and 13 are 3 everywhere: nothing is cut at 1440, and axe finds no violation. It does not
  see findings 1 and 6.
- Of the other pages, all but a few differ only in check 7 (0 to 2).

### Evidence for the low scores

| Check | What was counted or seen |
| --- | --- |
| 6 | In the blurred picture the first shapes are the chosen row of the list, then filled buttons, switches and selected radios. The page's name is never among the first three |
| 7 | 7 or 8 text steps on Accounts, Sandbox, Dispatch, Repos and Attention, 9 on Profiles |
| 4 | 17 stray left edges on Accounts and on Sandbox |
| 15 | 5 key stops before the page on You, 7 on Project, 8 on Workspace. On Pools one stop shows no focus |
| 16 | Introductions of 30 words and more, and "forge", "persona", "sandbox" and "harness" used before anything explains them |

![Accounts, blurred](world-class-ui-audit-settings/accounts-squint.png)

### The second reader

A second reader (an Opus sub-agent) scored two pages without seeing my scores.

| Page | Mine | Theirs | Where we differ |
| --- | --- | --- | --- |
| Accounts | 25 | 25 | No check differs |
| Sandbox | 26 | 26 | No score differs. For check 3 I count the level, the name "Sandbox" and the sentence about devops; they count the name and the npm packages |

They were between two scores on check 6 and 9 for Accounts, and on 3 and 16 for Sandbox. On their
own they also named the wall of text on Sandbox, the badge "signed out", the two filled buttons, and
lines between rows on one page and not on the other. **The equal totals say less than they seem to.** Half of the checks are counted by the same script.
And I settled two of mine after I had read theirs: check 8, where I was between 0 and 1 until they
measured the Memory panel's heading (13 px against 15), and check 9 on Sandbox, where I made my last
presses later. Only the other judged checks are two separate readings.

## Findings, by how much they hurt

"Real" means the cause is in the product's code. "Data" means the invented scene exaggerates it.

### 1. A dialog opened from Settings breaks its labels into single letters

| New persona, opened from Settings | The same dialog, opened from the Personas panel |
| --- | --- |
| ![From Settings](world-class-ui-audit-settings/dialog-from-settings.png) | ![From the panel](world-class-ui-audit-settings/dialog-from-panel.png) |

| New workspace, from Settings | Sign in with a token |
| --- | --- |
| ![New workspace](world-class-ui-audit-settings/dialog-workspace.png) | ![Token](world-class-ui-audit-settings/dialog-token.png) |

"Live" is 7 px wide and four lines high. "Token" is one letter a line.

A row asks whether it is on a settings page, and a dialog opened from there inherits the answer. So
it takes the page's markup (label and help in one box), while the page's styles, which start at
`.ui-settings-page`, do not reach the dialog. Label and help are then squeezed side by side.

**Where:** `settings/components.tsx:60`, `:333`, `:386`, `:585` and `App.css:7859-7862`
(`overflow-wrap: anywhere`). **One place.** Seen in New persona, New workspace, Sign in with a token
and Use this application. By the code also in the pool's forge token dialog
(`settings/HostForge.tsx:293`). The stories do not show it, because they draw the dialog without a
settings page behind it. **Real.**

### 2. The explanation is larger than the setting

![Your level](world-class-ui-audit-settings/your-level.png)

"Your level" opens with seven lines, about 130 words, before the first select. Sandbox, the picture
at the top, has an introduction, a line about files and four notes, then rows with up to seven lines
of help beside one switch. Attention has eight lines beside "Away summary".

Words before the first thing that can be changed: Network 296, Dispatch 258, Sandbox 245, Your level
225, Profiles 177, This machine 176. For comparison: Editor 27, Forges 26.

**Where:** `settings/components.tsx:640-644` draws help always; the words are in each page's `help`.
**Pattern 1.** **Real.**

### 3. A group heading is smaller than the rows under it

![General](world-class-ui-audit-settings/general.png)

"Starting chats", "Updates" and "Reports" are 13 px, the labels under them 14. The page's name is
15. The gap between the ranks is one pixel each, and the wrong way round at the group. On Accounts
and Profiles the headings of whole sections are ordinary row labels.

**Where:** `App.css:7905-7927`, `settings/components.tsx:351-440`. **Pattern 2.** **Real.**

### 4. A page of Settings may hold no setting

Rows such as "Quiet while you type: Always on", "Options: The chosen theme has no options" and
"No findings: Purlis can be read in every appearance" have a label, help and no control. Whole pages
are like that. The table under [What each page asks first](#what-each-page-asks-first) names them.

**Pattern 4.** **Real**, though empty lists here are partly **Data**.

### 5. Warnings are drawn as help, and help as warnings

On Sandbox the note "A chat as devops reaches none of its own hosts…: Allow them again below" is a
warning, drawn as one of four equal grey lines. The same sentence stands a second time as the help of
the row below. In dialogs the reverse happens: a plain explanation gets a filled band ("Its charter,
memory and todos are committed with the project").

![Lines in dialogs](world-class-ui-audit-settings/dialogs-lines.png)

**Where:** `settings/sandbox.tsx:414-447` and `:453-472`, `settings/SettingsTab.tsx:988-992`; the
band is `.came-back` (`App.css:3888`), used in about 100 lines of the window's code.
**Pattern 3.** **Real.**

### 6. A main button that is off cannot be read

"Create persona", "Create workspace" and "Use this application" stand at **1.16 : 1**: grey words on
the purple fill. The comment beside the rule says that these words hold 3 : 1, which is true on the
grey buttons and not on the filled one. It is also in the story of publishing a skill ("Open draft
pull request"). WCAG exempts disabled words, so axe is silent.

**Where:** `ui/button/button.css:287-289` over `:135-139`. **One place, in every form of the window.**
**Real.** See the first two pictures.

### 7. "Signed out" looks like a way of being signed in

![Accounts](world-class-ui-audit-settings/accounts.png)

Under "Signed in with", one account says "browser" and the other "signed out", in the same lavender
badge. The signed-out account offers only "Sign out". Two filled buttons compete under the table, a
third button touches them from below, and "Allow CI files" is 3 px from "Sign out". A press on a row
does nothing, though the row takes the keyboard.

In light the badges and buttons are easier to see, and the faults are the same:

![Accounts, light](world-class-ui-audit-settings/accounts-light.png)

**Where:** `settings/accounts.tsx:187-196`, `:241-243`; `ForgeBrowserSignIn.tsx:35-38`.
**One place.** **Real.**

### 8. At the smallest window the tables fall apart

![Accounts at 1024](world-class-ui-audit-settings/accounts-1024.png)

At 1024 x 768, the smallest the window goes, each row becomes a form although there is room beside
it. The badge stretches to a 212 px bar, the two buttons touch, and the text stands on the card's
edge with no inset. Phones and Your hosts do the same.

**Where:** `App.css:7780-7787` holds a table to 31rem under the cover up to 1100 px, so that
`ui/table/table.css:386-480` stacks it. **One place, on purpose**, to avoid sideways scrolling.
**Real.**

### 9. Lines between rows come and go

Compare General (finding 3, no line at all) with Accounts (a line between all rows). Harness has a
line between two of its three rows. You pages have them; General, Saving, Forges, Appearance and most
of Sandbox do not.

A row that can move between two files is wrapped in a `fieldset`. Each such row is then the first
child of its box, and the first row of a group gets no line.

**Where:** `App.css:7947-7950` with `settings/SettingsTab.tsx:908` and `ReadOnlyLine.tsx:98-111`.
**One place.** **Real.**

### 10. Lists have no layout

| Network | Enforcement log |
| --- | --- |
| ![Network](world-class-ui-audit-settings/network.png) | ![Log](world-class-ui-audit-settings/log.png) |

These lists keep the browser's own indent of 40 px, so they start right of every other control. Each
Remove stands under its sentence and touches the next one. The log shows times as
"2026-12-28T22:40:04.291Z", and its two entries are laid out differently. A host blocked once has
three outlined buttons.

**Where:** `App.css:7570-7576` styles `.granted-list li` and never the list;
`settings/policy.tsx:370-372` prints the time as it is stored. **Pattern 3.** **Real.** The years
after 58000 are **Data**.

### 11. One fact, several times on a page

- Theme: "Chosen here: Purlis", a badge "Your choice", an outline, and "Chosen here" on the card.
- The page's name again as its first row: Sandbox › Sandbox, Theme › Themes, Your colours › Colours.
- "This machine only" beside the list, in the introduction, and "Kept in `layout.json`" under it.
- Theme's introduction and its first row's help say the same sentence.
- The workspace's name three times on Workspace pages: in the head, in the select beside it, and in
  the sentence over the list.

![Theme](world-class-ui-audit-settings/theme.png)

**Pattern 1 of the first audit.** **Real.**

### 12. "not set" does not say what applies

Most selects at Project read "not set". Only Appearance and Your level add what happens then ("not
set — as this project"). The empty Version lock box says nothing either. See General in finding 3.

**Pattern 5.** **Real.**

### 13. Five kinds of empty

![Empty states](world-class-ui-audit-settings/empty.png)

From the top: small grey text (This machine), small centred text (Reports), text centred in a table
with its headings and a checkbox (Your hosts), full-size bright text (Dispatch), a filled bar
(Repos). The shared `EmptyState` is used on two pages, `settings/SentReports.tsx:27` and
`settings/lockRows.tsx:243`. **Pattern 3.** **Real.**

### 14. Dispatch explains a table that is not there

![Dispatch](world-class-ui-audit-settings/dispatch.png)

Under an empty table are three paragraphs in full-size text, larger than any help in Settings. They
explain boxes that appear only once an override is added. **One place.** `settings/dispatch.tsx`.
**Real**; the empty table is **Data**.

### 15. A form lives inside a row

![Profiles](world-class-ui-audit-settings/profiles.png)

"Add a profile" is always open, in the control column of a settings row, with rows of its own. Their
help is 170 px wide and wraps to six lines. Elsewhere an Add button opens a form under the table
(Your hosts), a dialog (Accounts) or a setup inside the page (Pools).

Labels stand in three places: left of the box in a dialog, left with the help under them on a page,
above the box in pool setup. **Where:** `settings/profiles.tsx`, `settings/Collection.tsx`,
`poolsetup/PoolStep.tsx`. **Pattern 3.** **Real.**

### 16. Removing looks different each time

| Page | Look | On a press |
| --- | --- | --- |
| Phones | red "Remove" | asks |
| Profiles | grey "Remove…" | asks |
| Network | grey "Remove" | acts at once |
| This machine | "Forget", "Revoke" (read in code) | not pressed |
| Workspace › Live | grey "Make local…", then a red "Make live" in the dialog | asks |

"Turn the sandbox on" and "Update the pin" act at once too, with no word that they will.
**Pattern 3.** **Real.**

### 17. The words of the file are on the page

![Forges](world-class-ui-audit-settings/forges.png)

"one block per [[forge]] in purlis.toml", "Forge 1: kind", "github", "stable", "dev", "Its first",
`[dispatch.profiles]`. A forge is four loose rows with a number, not one entry. "Kept in
`layout.json`" is on Accounts, whose text says the tokens are in the keychain.

**Pattern 5.** **Real.** "Kept in , on this machine only" with no file name is **Data**.

### 18. Pools is a page of its own kind

![Pools](world-class-ui-audit-settings/pools.png)

A card with a list, tabs and facts, its own headings and its own label style; the tabs start 18 px
right of the text over them. It opens on status. Its settings are behind the second tab.
**Where:** `settings/PoolCard.tsx`. **One place.** **Real.**

### 19. The list beside the page is long and mixes kinds

![The Project list](world-class-ui-audit-settings/nav.png)

Project has 22 entries and the files below them, more than a 900 px window shows. Theme and
Appearance stand apart, and the Theme page is the same at all three levels. "Set here" looks like a
button and is a filter. "Open vault…" is a button inside a sentence. With the
Skill studio on, a profile ("evenings") stands under Recorded skill acts and not under Harness &
profiles, because its pages are added after the studio's (`settings/project.ts:638-646`).
**Pattern 4.** **Real.**

### 20. Three kinds of fold

A black triangle ("1 host"), an arrow before the words ("Show each part") and an arrow after them
("Branches · 1"). The last two start 9 px right of the page's edge. The triangle is the browser's own
`<details>` (`settings/sandbox.tsx:265`), also in `NewProject.tsx:262`, `StartChat.tsx:1286` and
`Doctor.tsx:997`, although `ui/disclosure` exists. **Pattern 3.** **Real.**

### 21. Smaller things

- A radio's words stand 3 px higher than the label of its row.
- A yes or no is a switch, two radios (Reports) or a select (Saving).
- ⋯ stands 170 to 490 px from the control it belongs to, and only on some rows.
- "Add a cluster pool…" has the three dots of a dialog and opens inside the page.
- "Add host" is a small button and "Add a pool…" a normal one, above the table on the right in one
  place and below it on the left in the others.
- The hand emoji ✋ stands in help text three times on Attention.
- Theme has six buttons for the chosen theme, several of them off with no reason given.

## Where each part comes from

"Shared" is the family in `ui/`. "House" is one of the six settings pieces of ADR 0037, whose look is
in `App.css:7250-8410` and not in a family's own stylesheet.

| Part | Origin | Where |
| --- | --- | --- |
| Text box, area, slider | Shared, through house `Field` | `settings/components.tsx:911` |
| Switch, checkbox, select, cards, radios | Shared, through house `Choice` | `settings/components.tsx:1129` |
| Button, tooltip, tabs, menu | Shared; two sizes used for the same job | 78 small buttons in `settings/` |
| Badge | Shared; one colour for origin, method and state | `settings/components.tsx:825`, `settings/accounts.tsx:242` |
| Table | Shared; `ui-record-table` adds its own cell styles | `settings/accounts.tsx`, `HostsTable.tsx`, `phones.tsx` |
| Notice | Shared inside pages; **not** for the warning on top | see below |
| Row, group, page heading, help text | House | `settings/components.tsx:351`, `:530` |
| Row of buttons | House, a plain box with no layout of its own | `settings/components.tsx:1274` |
| Fold | Shared for groups; browser's own for hosts | `settings/components.tsx:419`, `settings/sandbox.tsx:265` |
| Empty state | Shared on two pages; a plain paragraph elsewhere | finding 13 |
| Card | Shared for a choice; pools have their own | `settings/PoolCard.tsx` |
| List with Remove | Its own thing | `App.css:7570` |
| Status line in a row | Its own thing | `App.css:7672` |
| Note on top of a page | Its own thing, drawn as help | `settings/SettingsTab.tsx:988` |
| Warning on top of a level | Its own thing | `settings/SettingsTab.tsx:742` |
| Refusal in a dialog | Its own thing, `.trouble` | `App.css:633` |
| Explanation in a dialog | Its own thing, `.came-back` | `App.css:3888` |

So every *control* is shared. No hand-drawn dialog, select or switch was found.

## Warnings on top of pages

![The warning on top](world-class-ui-audit-settings/warning-on-top.png)

Two lines of ordinary text above the page's name, with no mark, colour or button. I saw it only for a
file that cannot be read (the invented core answers with an empty file after a save, so the file's
name is missing: **Data**). The list of refused values is read from the code.

| What | Drawn by | What brings it up | Said elsewhere |
| --- | --- | --- | --- |
| "purlis does not take this from the files as they stand:" and a list | By hand, over **every** page of Project or Workspace. `settings/SettingsTab.tsx:742-767`, found at `:265-293` and `:419` | A value in `purlis.toml`, `purlis.local.toml` or the workspace's file that purlis refuses, or a file it cannot read | Yes: the same sentence is on the field's own row. Nowhere outside Settings |
| Notes under the introduction (Sandbox up to seven, Repos and Saving, Persona hosts, Appearance) | By hand, as help text. `settings/SettingsTab.tsx:988` | The page's own facts, some of them warnings | Sandbox: again on the row below |
| "The workspace was removed" or "there is none" | `Notice` in Settings' head. `App.tsx:4175` | The workspace shown is gone | No |
| Pools: about 20 notices, over the card or in it | `Notice`. `settings/pools.tsx:855-1909`, `PoolKept.tsx`, `PoolLimits.tsx`, `OlderRunners.tsx:151`, `HostForge.tsx:194` | A runner that is gone, moved, newer or refused; a limit that waits; a profile signed out | Partly, below |
| Dispatch: seven | `Notice`. `settings/DispatchGrants.tsx:1331-1551`, `dispatch.tsx:319` | Grants that cannot be read or were changed | Partly |
| Repo locks, allowed lists, network: seven | `Notice`. `lockRows.tsx:312`, `GrantedList.tsx:114-347`, `NetworkLists.tsx:61-369` | An act that was refused or done | No need: it answers a press |

Seven of these say something that nothing outside Settings says. For two of them it means that no
chat can start: `project-not-held` (`settings/pools.tsx:1765`) and `pool-runner-elsewhere` (`:1508`).
The others are `pool-newer-runner` (`:1353`), `pool-limit-waits` (`PoolLimits.tsx:99`),
`pool-code-file-unreadable` (`:247`), `dispatch-seals-unread` (`DispatchGrants.tsx:1383`) and
`pools.read` (`pools.tsx:1909`). The list is that of #10896; the triggers and tones are in its report.

**In answer to the question:** the warning stands on top only in Settings because only Settings has
this hand-made block. The rest of the window sends its warnings to Notices.

## What each page asks first

Words on the page before the first thing that can be *changed* (a box, switch, select or radio), and
in all, counted by script in the invented scene. "–" means the page has nothing to change. A button
that acts is not counted as a setting.

| You | Before the first setting | In all | What it is |
| --- | --- | --- | --- |
| Text | not counted (a slider) | 49 | Settings |
| Theme | 96 | 288 | Settings, statements, acts |
| Density and fonts | 50 | 136 | Settings |
| Motion and contrast | 56 | 112 | Settings |
| Your colours | 68 | 68 | Settings |
| Editor | 27 | 111 | Settings |
| Chats list | 40 | 221 | Settings |
| Attention | 59 | 447 | Settings, statements |
| Reports | 46 | 124 | Settings, a log |
| Diagnostics | 59 | 120 | Settings |
| This machine | 176 | 191 | Three lists, then one setting |
| Browsers | 53 | 108 | Settings |
| Pools | – | 103 | **Status and acts**; settings behind a tab |
| Phones | 85 | 138 | A list, then settings |
| Accounts | – | 307 | **Lists and acts** |
| Ready for all users | – | 53 | **Status** |
| Profiles | 177 | 215 | A list, then a form |
| Previews | 51 | 51 | Settings |

| Project | Before the first setting | In all | What it is |
| --- | --- | --- | --- |
| General | 54 | 126 | Settings |
| Saving | 92 | 294 | Settings, an act |
| Harness & profiles | 40 | 91 | Settings, a list |
| Skills | – | 83 | **A table with acts** |
| Skill sources | – | 76 | **Read only** |
| Recorded skill acts | – | 57 | **A log** |
| Policy | – | 95 | **Read only** |
| Enforcement log | – | 67 | **A log** |
| Sandbox | 245 | 684 | Notes, a status with acts, settings |
| Your hosts | 26 | 39 | A list |
| Your level | 225 | 450 | Settings |
| Persona hosts | – | 69 | A list |
| Network | 296 | 451 | **Lists, a log and acts**, then a box |
| Dispatch | 258 | 521 | A link, a table, lists |
| Chats | 99 | 99 | One setting |
| Runs on | 56 | 68 | One setting, an act |
| Forges | 26 | 60 | Settings |
| Repo locks | – | 78 | **Status** |
| Extensions | – | 32 | **A link** |
| Theme | 96 | 288 | The same page as You › Theme |
| Appearance | 60 | 96 | Settings |

| Workspace | Before the first setting | In all | What it is |
| --- | --- | --- | --- |
| Live | – | 35 | **A status with one act** |
| Repos | 40 | 84 | A list with ticks |
| Runs on | 47 | 67 | One setting |
| Sent to runners | 67 | 99 | Settings |
| Dispatch | – | 46 | **A table**, nothing to change until an override exists |
| Extensions | – | 32 | **A link** |
| Theme | 96 | 288 | The same page as You › Theme |
| Appearance | 70 | 144 | Settings |
| Skills | – | 112 | **A link and a table with acts** |

**15 of 48 pages have nothing to change as they stand in this scene.** Some would have more with real data:
a list that is empty here may hold switches.

## Dialogs and forms

There are about 100 uses of the dialog family in some 75 files, and no dialog outside it. All open at
the same height, 600 px wide or 800, with the title at 16 px and the answers at the bottom right. As a
frame this is the calmest and most even part of what I audited. What goes inside is less even.

**Opened in the busy window (14):** New persona and New vault from their panels; New persona and New
workspace from Settings; Start a chat; Sign in with a token; Use this application; Allow CI files;
Remove signing; Pair a phone; Remove phone; Remove profile; What a report sends; Make live. Add a
cluster pool opened inside the page.

**Seen in stories only:** Ask a persona, Set up signing, the list that confirms several things (Put
folders away), pool setup's steps, the forge token of a pool, publishing a skill (a page, not a
dialog).

**Read in code only:**

- *Forms:* Add a Docker pool, New project, New branch, New skill and its copies, Publish a project,
  Add a vision, Rename a chat, tab or workspace, Link a work item, Pin to a workspace, a secret's
  value, the vault's entry forms, a persona's profile, Sign in with GitHub and with GitLab.
- *Approving:* Approve a project, Approve an extension, the extensions list.
- *Reading:* About, Doctor, Updates, a brief, an answer, an artifact's history and links, pane links,
  ask rules, a skill's budget and sources, sent reports.
- *Asking first:* delete a vault or workspace, remove a persona or repo, end a chat or task, close a
  project, quit, relaunch, restart without a sandbox, unsaved work, merge changes, discard a held
  runner, remove a pool, saving and undoing in the editor.

| Seen in them | Where |
| --- | --- |
| Broken labels when opened from Settings | finding 1 |
| The main button cannot be read while it is off | finding 6 |
| New persona has a rule under its last row and another over the buttons, 16 px apart | first pictures |
| Three ways to say something: plain text, a filled band, a tinted band. The bands have square corners, everything around them round ones | finding 5 |
| A label beside a tall group stands at its middle (Ask a persona), on a page at its top | `App.css:7836-7841` |
| "Make live" is as red as "Remove signing" | `LiveDialog.tsx:138` |
| Start a chat has cards 90 px high for one line each, and an empty half on the left | `StartChat.tsx:863` |
| Approving a project shows up to six kinds of plain lists under small grey headings, one after another | `ApprovePlane.tsx:102-190`, read only |
| A signing box has an amber edge both for "macOS will ask next" and for a key to copy | the story |

## What could not be checked

- **The warning on top with a refused value in it.** The scene has none. The other form was seen.
- **Most dialogs**: the lists above say which were opened, seen or read. The answers of the invented
  core are often empty, so some dialogs show less than they would.
- **A crash that is not the product's.** "Sign in with GitLab" empties the prototype's window, because
  its page has no `crypto.randomUUID`. That dialog was therefore only read. After "Turn the sandbox
  on" and a switch on Sandbox, the page jumped to Harness & profiles: the invented core answers a save
  with a file that does not read, and the page of that file goes. I did not try it in the app.
- **A profile's own page** ("evenings") was not opened. All 48 other pages were.
- **WebKit and Linux**, high contrast, other themes and larger text. All pictures are Chromium on a Mac.
- **Light** was looked at on five pages and **1024 x 768** on seven, not on all.
- **Speed.** The Mac was loaded and the core is invented.
- Counts, presses and key walks used a wrapper around the prototype's own code, to start fewer
  browsers.
