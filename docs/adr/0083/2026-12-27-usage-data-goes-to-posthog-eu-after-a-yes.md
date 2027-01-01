# Amendment, 2026-12-27: Usage data goes to PostHog in the EU, and only after a yes (#10704)

Status: **accepted** (2026-12-27) by the operator, in the grilling behind the spec *opt-in Usage
data* (#10702). It settles what §9 left open about product telemetry (OB-12): who receives it,
what is in it, and how a person is asked. Nothing here changes code.

§9 says product telemetry is a closed registry of its own, off until the person turns it on,
shown in a local viewer and listed in the network log. All of that stands. **Usage data** is the
name a person sees for it. The desktop app and the iPhone app send it. The command line, runners
and the documentation site do not.

It answers four questions (the fourth since #10805), and an event that serves none of them is not collected:

1. Do new people reach a first working chat, and where do they stop?
2. Do they come back in later weeks?
3. Which main features get used?
4. Where do people get stuck in purlis's own screens?

## Who receives it

- **PostHog, in the EU, is the one recipient.** EasyDMARC, Inc. is the company responsible.
- **The recipient is reached through one adapter compiled into purlis.** purlis's own events never
  name PostHog, so the service can be replaced without touching the code that records them. No
  project, extension or remote setting can add a recipient or change its address.
- **Changing the company or the recipient means asking again.** A yes records its day, the version
  of the privacy notice, the company and the recipient. When the company or the recipient changes,
  or what the notice says about the data does, sending pauses until the person has answered again.
- **The privacy notice ships inside both apps**, from one text file in the repository, and is read
  offline. Each build shows the text it was made for. Moving where the notice is published changes
  no terms, so it asks nobody again.
- **Only the release workflow's builds can send**, stable and dev. PostHog's project key is built
  in from a release secret. It can send and cannot read. A build without it does not ask and cannot
  send.
- **Crash reports keep their own path**: Sentry, with a consent of their own (O9, ADR 0118). A yes
  to one is never read as a yes to the other.

## The answer

- **Nothing is kept or sent before the yes.** At the yes, and each time purlis starts under
  it, a milestone that may have happened unrecorded is noted on the device as passed, and is never
  sent. (Since #10957 only at the yes and after a time purlis was not recording:
  [2026-12-31](2026-12-31-a-milestone-is-told-whenever-it-first-happens.md).)
- **It is asked once, as a choice of its own.** Someone new answers it beside the choices about
  reports. Someone who already answered those gets one Inbox Notice, and their earlier answers are
  never read as a yes to this.
- Nothing is preselected. Not now, closing the question, and a missing or unreadable answer are
  all a no.
- On a computer the answer is the machine's, never a project's, and only the window can give or
  change it. No chat can read it, change it or answer for the person. Nor can a chat read the
  network log, which says when the device sent, and so that the person said yes.
- `DO_NOT_TRACK` wins over a yes.
- **Turning it off** stops sending, and deletes everything of Usage data from the device: the ID,
  the IDs before it, what is waiting and the list of what was sent (ruled 2026-12-28, #10806).
  Only what stops a repeat stays: the no itself, which milestones were told or had passed, and the
  day of the last send. The window is handed the deleted IDs once, in memory only, so that it can
  offer **Delete my data**. After that the device no longer knows them.
- **The phone answers and sends for itself.** It asks after pairing, keeps its own answer and its
  own ID, and its data never passes through the computer. A yes on one device says nothing for
  another.

## The ID

- **Each device that said yes has a random ID, made only after the yes and replaced after
  13 months.** It comes from nothing about the machine or an account. It is not ADR 0066's device
  id and is not derived from it. purlis still never sends that one to a service by itself.
- A person's devices are never linked to each other.
- So Usage data is **pseudonymous**, and is never called anonymous: for as long as an ID lasts,
  one device's events can be told to be the same device's.

## What is sent

**The list is closed.** An event or a field that is not here needs a change to this record. The
setup steps and their reasons are fixed in the code, in the same one place as the events.

| Event | When | Fields of its own |
|---|---|---|
| Milestone | once per device | which one: first project opened, first chat started, first chat answered, first task dispatched, phone paired |
| Setup blocked | once per device for each step | the step, and a reason from a fixed list |
| Daily summary | once per active day | agents used (Claude Code, Codex, opencode, or *other*); for chats, tasks, browser, skills, change review, remote runners and phone, a range: 0, 1, 2–5 or 6+; and where the person got stuck, by [the list below](#where-a-person-gets-stuck) |

- Every event also carries the ID, the event format's version, purlis's version and channel, the
  OS and its main version, computer or phone, on the team's own devices a mark that says so, and
  an event ID (`event_id`).
- **The event ID is only for telling a repeated send from a new event.** It is random, made for that
  one event, and comes from nothing about the device, the person, the time or the ID. A retry
  carries the same one. It is in the exact bytes Settings shows, and **Don't send** deletes the ones
  that are waiting, with their events.
- **It carries the day and never the time.**
- **Never in it:** code, prompts, chats, file paths, error text, or the names of projects,
  workspaces and personas; model names, spend, language or location; sandbox or vault settings. No
  field holds free text, so none of these can be passed by mistake.
- **§9's *"nothing from a harness"* holds.** purlis counts which agents it started itself. It reads
  no harness's telemetry, and not the event log, the audit, the OTel pipeline or a chat.
- A device sends at most once a day, after a random delay. What has waited 7 days is dropped.
- Each event asks PostHog for no person profile and no location lookup, and storing the IP address
  is turned off in the PostHog project.

## Where a person gets stuck

Added by #10805, for the fourth question. The daily summary says, for a screen on a fixed list, that
the person got stuck there, in one of three ways, each as a range (1, 2–5 or 6+):

| Screen | `left_unfinished` | `pressed_again` | `refused` |
|---|---|---|---|
| Setup: the welcome's pages and the guided steps | `setup_left_unfinished` | `setup_pressed_again` | `setup_refused` |
| Start a chat | `start_chat_left_unfinished` | `start_chat_pressed_again` | `start_chat_refused` |
| Dispatch a task | `dispatch_task_left_unfinished` | `dispatch_task_pressed_again` | `dispatch_task_refused` |
| Pair a phone | `pair_phone_left_unfinished` | `pair_phone_pressed_again` | `pair_phone_refused` |
| Change review: a branch's or a task's changes, and the question before a task's branch is merged, discarded or deleted | none | `change_review_pressed_again` | `change_review_refused` |
| Settings | none | `settings_pressed_again` | `settings_refused` |

- **Left unfinished**: a flow was opened, and closed by its way out (Cancel, Back, Not now or Esc) without
  being finished or under way. Change review and Settings have nothing to finish, so they have no such field.
- **Pressed again**: one button was pressed three times or more within three seconds, once for each
  such run of presses. A double click and a held key are not it, nor is a button meant to be pressed
  again, such as Next.
- **Refused**: within 30 seconds of something the person did, the screen said that an input or an
  action was refused. Once for each thing they did. What it said is not read, so a second try that
  leaves the same refusal standing is not counted again, and a refusal that takes longer is missed.
- **A field is there only where it happened.** A screen with none is not named.
- **The screens and the ways are closed types** in the one crate that makes the events. A word that is
  on neither list is dropped, and a new screen tells nothing until it is on the list and in this record.
- **Never on the list: a screen about a vault, the sandbox or a permission.** A part of a listed screen
  that is about one is left out, as Start a chat's sandbox choice is. So is every Settings page about
  a vault, a sign-in, the sandbox, or what a chat, a persona or a phone may reach. Which Settings page
  it was is never told.
- **Never kept or sent**: what was typed, which button or item it was, any name, how many items a screen
  held, the order, or the time. The window holds the last button pressed until the next press, to tell
  one from another, and passes on only the screen and the way.
- **Counted only under a standing yes**, on the device, no higher than six, and deleted with the day or
  by a no, as the other counts are.
- **Getting stuck makes no day active.** The [2026-12-29
  amendment](2026-12-29-an-active-day-is-one-the-person-did-something-in.md) stands as it is, so a day
  on which the person only got stuck sends no summary, and its counts go with it, never into a later
  day's. *Setup blocked* covers part of that: it is an event of its own, on any day, for a sign-in, a
  missing git, creating or getting a project, the local project, a missing agent and a chat's start
  that were refused. It is told once per device for each of those, until the first chat is answered.
  **What is still missed** on a day that is not active: a setup that was left unfinished, a button
  pressed again in it, a refusal that is none of those steps or comes a second time, and all of the
  other five screens (#11183).

## How §9's no-account rule still holds

- **PostHog is a third party, not a purlis server.** *"No network calls to Charter's servers
  without an account, except the signed updater"* (X50) still holds, with the exceptions §9 and its
  amendments already name, and Usage data adds no purlis address. It is the same reading ADR 0118
  gives the Report intake.
- **Each send is in the network log**, as X50 asks of every third-party call a feature makes,
  under a feature of its own, as a third party. Settings shows what is waiting and what was sent,
  each as its exact bytes.
- **The weekly count stays apart.** It is the updater's, it carries no identifier, and it is not
  Usage data. The switch D-OB17c left for later is its own: changing one does not change the other.
- **O4 gives an org's admin the choice of where members' telemetry goes.** That does not reach
  Usage data yet. It waits for organisation accounts, as it does for reports.

## What this costs

- **The numbers are small and lean one way.** They come only from people who said yes, and the
  first-chat ones only from people who said so before their first chat. They are a hint, not a
  count of users.
- **PostHog sees the IP address and the moment a send arrives**, as any server does. The
  person is told plainly that it sees the address, which is not stored. The random delay blurs the
  moment: it does not say when something was done, or when purlis was opened. It does not hide that
  purlis was open around then, because only an open purlis sends.
- **A first answer that comes while nothing is recorded is never told.** As purlis starts under a
  standing yes, it notes as passed what may have happened while it was not recording, such as under
  `DO_NOT_TRACK`. It cannot always tell, and then takes it that it had. So someone who said yes on
  their first day, and reached their first answer only after opening purlis again on a later day, is
  not counted (#10806). (Replaced: since #10957 that
  person is counted, and this is judged only after a time purlis was not recording:
  [2026-12-31](2026-12-31-a-milestone-is-told-whenever-it-first-happens.md).)
- **A new question needs a new event**, and so a change to this record and a release. That is the
  price of a list a person can read.

## What was rejected

- **PostHog's Rust SDK.** It is made for servers, and it collects and sends more than this list
  allows. purlis writes its own small sender, so the bytes are the ones shown to the person.
- **Session replay and autocapture.** They record whatever is on the screen or pressed, and in
  purlis that is a person's code, prompts and chats. Leaving things out afterwards is the filter
  §9 already refused.
- **Remote feature flags.** The app would have to ask the service what to do, which is another
  call, and a server could then change how purlis behaves on someone's machine. The yes is to
  sending a short list of facts, not to taking instructions.
- **A relay of our own.** It would be a call to a purlis server without an account, which §9
  forbids, and a service to run that sees every device's IP address.
- **An event for every click.** It answers none of the four questions better than a daily range
  does, and it would show how a person's day went.
