# Amendment, 2026-12-27: Usage data goes to PostHog in the EU, and only after a yes (#10704)

Status: **accepted** (2026-12-27) by the operator, in the grilling behind the spec *opt-in Usage
data* (#10702). It settles what §9 left open about product telemetry (OB-12): who receives it,
what is in it, and how a person is asked. Nothing here changes code.

§9 says product telemetry is a closed registry of its own, off until the person turns it on,
shown in a local viewer and listed in the network log. All of that stands. **Usage data** is the
name a person sees for it.

It answers three questions, and an event that serves none of them is not collected:

1. Do new people reach a first working chat, and where do they stop?
2. Do they come back in later weeks?
3. Which main features get used?

## Who receives it

- **PostHog, in the EU, is the one recipient.** EasyDMARC, Inc. is the company responsible.
- **The recipient is reached through one adapter compiled into purlis.** purlis's own events never
  name PostHog, so the service can be replaced without touching the code that records them. No
  project, extension or remote setting can add a recipient or change its address.
- **Changing the company or the recipient means asking again.** A yes records its day, the version
  of the privacy notice, the company and the recipient. When the notice's company or recipient no
  longer matches, sending pauses until the person has answered again.
- **Only a release build can send.** PostHog's project key is built in from a release secret. It
  can send and cannot read. A build without it does not ask and cannot send.
- **Crash reports keep their own path**: Sentry, with a consent of their own (O9, ADR 0118). A yes
  to one is never read as a yes to the other.

## The answer

- **Nothing is kept or sent before the yes.** A milestone that had already passed by then is noted
  on the device as passed, and is never sent.
- Nothing is preselected. Not now, closing the question, and a missing or unreadable answer are
  all a no.
- The answer is the machine's, never a project's, and only the window can give or change it. No
  chat can read it, change it or answer for the person.
- `DO_NOT_TRACK` wins over a yes.
- **Turning it off** stops sending, and deletes the ID and everything waiting.
- **The phone answers and sends for itself.** It asks after pairing, keeps its own answer and its
  own ID, and its data never passes through the computer. A yes on one device says nothing for
  another.

## The ID

- **Each device has a random ID, made only after the yes and replaced after 13 months.** It comes
  from nothing about the machine or an account. It is not ADR 0066's device id, which purlis still
  sends to no service, and it is not derived from it.
- A person's devices are never linked to each other.
- So Usage data is **pseudonymous**, and is never called anonymous: for as long as an ID lasts,
  one device's events can be told to be the same device's.

## What is sent

**The list is closed.** An event or a field that is not here needs a change to this record.

| Event | When | Fields of its own |
|---|---|---|
| Milestone | once per device | which one: first project opened, first chat started, first chat answered, first task dispatched, phone paired |
| Setup blocked | once per device for each step | the step, and a reason from a fixed list |
| Daily summary | once per active day | agents used (Claude Code, Codex, opencode, or *other*); for chats, tasks, browser, skills, change review, remote runners and phone, a range: 0, 1, 2–5 or 6+ |

- Every event also carries the ID, the event format's version, purlis's version and channel, the
  OS and its main version, computer or phone, and, on the team's own devices, a mark that says so.
- **It carries the day and never the time.**
- **Never in it:** code, prompts, chats, file paths, error text, or the names of projects,
  workspaces and personas; model names, spend, language or location; sandbox or vault settings. No
  field holds free text, so none of these can be passed by mistake.
- **§9's *"nothing from a harness"* holds.** purlis counts which agents it started itself. It reads
  no harness's telemetry, and not the event log, the audit, the OTel pipeline or a chat.
- A device sends at most once a day, after a random delay. What has waited 7 days is dropped.
- Each event asks PostHog for no person profile and no location lookup, and storing the IP address
  is turned off in the PostHog project.

## How §9's no-account rule still holds

- **PostHog is a third party, not a purlis server.** *"No network calls to Charter's servers
  without an account, except the signed updater"* (X50) is unchanged, and Usage data adds no purlis
  address. It is the same reading ADR 0118 gives the Report intake.
- **Each send is in the network log**, as X50 asks of every third-party call a feature makes,
  under a feature of its own. The sent list beside it shows the exact bytes. The network log built
  today is the computer's; the phone's sends need their place in one before the phone sends (#10713).
- **The weekly count is unchanged.** It is the updater's, it carries no identifier, and it is not
  Usage data.
- **O4 gives an org's admin the choice of where members' telemetry goes.** That does not reach
  Usage data yet. It waits for organisation accounts, as it does for reports.

## What this costs

- **The numbers are small and lean one way.** They come only from people who said yes, and the
  first-chat ones only from people who said so before their first chat. They are a hint, not a
  count of users.
- **PostHog sees the IP address and the moment a send arrives**, as any server does. purlis says so
  plainly about the address, asks for it not to be stored, and delays each send by a random time.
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
- **An event for every click.** It answers none of the three questions better than a daily range
  does, and it would show how a person's day went.
