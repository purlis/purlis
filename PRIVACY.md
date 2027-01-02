<!--
purlis's privacy notice: the one text both apps ship and show, from their own build, offline.
The app draws everything below the title. What it says about the data, the company or the
recipient is what a person says yes to (ADR 0083, amended 2026-12-27). Whoever changes any of
those here raises the notice's version in the recipient's terms (`Terms::notice`) in the same
change: that number is what asks everyone again, and nothing raises it by itself. #10716 completes it: each "To be completed" below is a gap left for it.
Only this comment, above the title, is not drawn.
-->

# Privacy notice

**This is a draft.** It is not finished, and the places marked "To be completed" are still to be
written.

## What this covers

This notice covers Usage data and Crash reports. Each is a choice of its own. Neither is sent unless
you say yes to it, and a yes to one is never a yes to the other.

For Usage data, a computer and a phone each ask you and send for themselves. A yes on one says
nothing for the other.

## Who receives it

EasyDMARC, Inc. is the company responsible. Usage data goes to PostHog, in the EU. Crash reports go
to Sentry, in the EU.

To be completed: how to reach the company.

## What Usage data is

Usage data answers four questions: whether new people reach a first working chat, whether they
come back in later weeks, which main features are used, and where people get stuck in purlis's own
screens.

At most once a day, purlis sends:

- a few first times, each told once: your first project opened, first chat started, first chat
  answered, first task dispatched and phone paired
- a step of setup that could not be done, with a reason from a fixed list
- one summary for each day you did something in purlis: which agents were used and, for each main
  feature, whether there were 0, 1, 2–5, or 6 or more, such as chats, tasks or browsers. It counts
  what your agents did that day too. A day when only agents worked, or purlis was just left open,
  has none
- in that summary, where you got stuck: that you left something unfinished, pressed the same button
  again and again, or were refused, and whether that was 1, 2–5, or 6 or more times. It covers setup,
  starting a chat, dispatching a task, pairing a phone, reviewing changes and Settings, and no screen
  about vaults, the sandbox or permissions. It never says what you typed or which button it was

Each one also carries a random ID for this device, a random number that tells a repeated send from
a new one, the day but never the time, your purlis version and channel, your operating system and
its main version, whether this is a computer or a phone, and the version of the format it is written
in. On the purlis team's own devices, a mark says so.

On an iPhone, what is due is sent while the app is open, often just as you open it. A computer that
was off when a send was due waits a short random time first. An iPhone does not, so the moment a send
arrives can say when the app was open.

## What is never in it

Your code, prompts, chats, file paths, error text, and the names of your projects, workspaces and
personas are never in Usage data. Neither are model names, what you spend, your language, your
location, or your sandbox and vault settings.

## The random ID

The ID is made only after you say yes. It comes from nothing about your device or your accounts,
and your devices' IDs are never linked to each other. It is replaced after 13 months.

Usage data is pseudonymous: while an ID lasts, what one device sent can be told to be from the same
device.

## Your IP address

PostHog sees your IP address when purlis connects to it, as any service does. It is not stored, and
it is not used to find where you are.

## What a Crash report is

When purlis crashes, or its window meets an error it did not expect, a Crash report says where that
happened, the error, and your purlis and OS versions. Before it leaves, purlis takes file paths out
of the error, and the project and workspace names and the secrets it can identify.

To be completed: the rest of what Crash reports need said here.

## How long it is kept

Usage data is kept for up to 14 months.

To be completed: how long Crash reports are kept.

## Seeing it, stopping it and having it deleted

While you send Usage data, you can read what was sent on the device it left, exactly as it was sent.

You can say no at any time. purlis then stops sending, and deletes from your device every ID,
everything waiting, what it counted and the list of what was sent. It keeps your no, which first
times are done with, the day it last sent and the last day it counted, so that nothing is told twice.
If `DO_NOT_TRACK` is set where purlis starts, no Usage data is sent, whatever you answered.

To have what was already sent deleted, write to us with your device's ID, and the ID it had before
if it was replaced. The IDs are the only thing that finds it. Saying no deletes them from your
device, and purlis offers them to you once more then, until its window closes.

To be completed: the address to write to.

## When this changes

If the company, who receives the data, or what this notice says about the data changes, purlis stops
sending Usage data until you have answered again.
