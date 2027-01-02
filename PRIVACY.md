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

This notice covers Usage data, Crash reports and agent drafts. Each is a choice of its own. None is
sent unless you say yes to it, and a yes to one is never a yes to another.

For Usage data, a computer and a phone each ask you and send for themselves. A yes on one says
nothing for the other. Crash reports and agent drafts are sent only by the purlis app on a computer.
The iPhone app and the `purlis` command send none.

An agent draft is a report about purlis itself, written by an AI agent in a chat, or by purlis when
it fails in one.

## Who receives it

EasyDMARC, Inc. is the company responsible. Usage data goes to PostHog, in the EU. Crash reports go
to Sentry, in the EU.

Agent drafts go to Sentry, in the EU. One you file yourself while signed in to GitHub goes to GitHub
instead, as a public issue or comment on purlis's repository, under your GitHub account.

To be completed: how to reach the company.

## Why purlis collects it, and on what basis

Usage data is collected to learn how purlis is used: the four questions below. Crash reports are
collected so that the people who make purlis can find and fix crashes and errors. Agent drafts are
collected so that they hear what does not work in purlis.

The only basis is your yes, which data protection law calls consent. purlis works the same without
it. You can take it back at any time, for each on its own. Taking it back stops what would be sent
from then on. It does not call back what was already sent.

## What Usage data is

Usage data answers four questions: whether new people reach a first working chat, whether they
come back in later weeks, which main features are used, and where people get stuck in purlis's own
screens.

At most once a day, a computer sends:

- a few first times, each told once: your first project opened, first chat started, first chat
  answered, first task dispatched and phone paired
- a step of setup that could not be done, with a reason from a fixed list, until your first chat is
  answered
- one summary for each day you did something in purlis: which agents were used (Claude Code, Codex,
  opencode or another) and, for each of chats, tasks, browsers, skills, change review, remote
  runners and chats reached from a phone, whether there were 0, 1, 2–5, or 6 or more. It counts what
  your agents did that day too. A day when only agents worked, or purlis was just left open, has
  none
- in that summary, where you got stuck: that you left something unfinished, pressed the same button
  again and again, or were refused, and whether that was 1, 2–5, or 6 or more times. It covers
  setup, starting a chat, dispatching a task, pairing a phone, reviewing changes and Settings, and
  no screen about vaults, the sandbox or permissions. It never says what you typed or which button
  it was

An iPhone sends only that daily summary. In it are the agents of the chats you used from the phone,
how many chats and change reviews, and where you got stuck in starting a chat, pairing, reviewing
changes and Settings.

Each one also carries:

- a random ID for this device
- a random number that tells a repeated send from a new one
- the day, and never the time
- your purlis version and channel
- your operating system and its main version
- whether this is a computer or a phone
- the version of the format it is written in
- on the purlis team's own computers, a mark that says so

It asks PostHog to make no profile of you and to look up no location.

On an iPhone, what is due is sent while the app is open, often just as you open it. A computer that
was off when a send was due waits a short random time first. An iPhone does not, so the moment a
send arrives can say when the app was open.

## What is never in Usage data

Your code, prompts, chats, file paths, error text, and the names of your projects, workspaces and
personas are never in Usage data. Neither are model names, what you spend, your language, your
location, or your sandbox and vault settings.

## The random ID

The ID is made only after you say yes. It comes from nothing about your device or your accounts,
and your devices' IDs are never linked to each other. It is replaced after 13 months. Your device
keeps the one before for up to 14 months more, so that you can ask for what was sent under it to be
deleted. It is never sent again.

Usage data is pseudonymous: while an ID lasts, what one device sent can be told to be from the same
device.

## Your IP address

PostHog sees your IP address when purlis connects to it, as any service does. It is not stored, and
it is not used to find where you are.

Sentry sees your IP address too, when purlis connects to it to send a Crash report or an agent draft.
GitHub sees it when purlis files one there.

To be completed: whether Sentry stores your IP address.

## What a Crash report is

After your yes, purlis makes a Crash report when it crashes, or when its window meets an error it
did not expect. On a Mac, a crash so sudden that nothing could be said as it happened is reported
the next time purlis starts.

A Crash report holds:

- the error's name and message, or, for a sudden crash, the system's name for it
- where it happened: a file and line in the code purlis is built from, or in its window's script.
  For a sudden crash, the steps purlis was in: names of program files and system libraries, a
  position in each, their sizes and identifiers, and your processor's type
- your purlis version and channel
- your operating system's name and full version
- the date and time, to the second
- a random number for this one report, and a code made from where or what the error was and the
  purlis version, which groups the same error together

It carries no ID of you or your device. The same error in the same version is not sent again while
your computer still lists the first. purlis counts it, and the next report that leaves says how
often each earlier one happened again. If you allowed agent drafts, that includes the counts for
purlis failures drafted there.

The error's message is free text. Before it leaves, purlis takes out what it can identify: file
paths from the top of the disk or from your home folder, lines that look like a password, key or
token, values from your environment, and the names of your projects, workspaces, repos, personas and
vaults. It cannot know everything. A path written in an unusual way, a very short name, or words from
what you were working on can stay in the message if the error quoted them. Nobody, you included,
reads a report before it leaves.

To report a sudden crash, purlis on a Mac writes a file that holds parts of its memory as it
crashes, whether or not you said yes. That memory can hold what you were working on. The file stays
on your Mac and is never sent: only the list above is taken from it. purlis deletes it when it
starts and finds it more than 14 days old.

When the service cannot be reached, a report waits on your computer for up to 14 days.

## What an agent draft is

After you allow agent drafts, an agent in a chat can write a report of a bug in purlis or of
something it lacks. purlis writes one itself when it fails inside a chat, or when the sandbox blocks
something purlis was doing there.

A draft holds:

- a title and a text. An agent writes these in its own words. In a draft purlis writes, they are the
  command or operation that failed, with its exit code and error, or the kind of path or host that was
  blocked, and what the agent adds about what it was doing
- your purlis version, your operating system and your processor's type
- which agent program ran the chat, its version, and whether the chat had no persona, one from a
  purlis template or your own. The persona's name is not in it

Before the draft is kept, purlis takes out what it can identify: lines that look like a password, key
or token, values from the environment variables purlis itself runs with, the project folder's path
and paths from your home folder, and the names of that project's workspaces, repos, personas and
vaults. It cannot know everything. Code, words from your chats, names and secrets purlis does not
recognise, and a path written in an unusual way can stay if the agent wrote them.

A draft waits in your Inbox, where you can read it, change it, File it or Dismiss it. What you change
goes as you wrote it. It is not sent until you press File, unless you chose Send without asking.

When you press File while signed in to GitHub, purlis first searches GitHub for issues like it, with
words from its title. Then it is filed there. When you are not signed in, it goes to Sentry.

With Send without asking, drafts go to Sentry unread, never to GitHub, at most five a day. Each waits
a few seconds with Undo first. What the agent adds after its draft has left is sent after it, unread.

What goes to Sentry also says the date and time, your purlis channel, your operating system's full
version, whether it was a bug or a request, whether you filed it or it went unread, whether you
changed it, a random number, and for a failure of purlis itself a code that groups the same failure
together. It carries no ID of you or your device. The same failure of purlis again is counted, not
drafted again, and the count can go with a later report.

## How long it is kept

Usage data is kept for up to 14 months. On your device, what has waited 7 days to be sent is dropped
unsent.

To be completed: how long Crash reports are kept.

To be completed: how long an agent draft sent to Sentry is kept.

A draft filed on GitHub is a public issue or comment, and stays there until it is removed.

On your computer, a draft you have not filed is dropped after 14 days, the next time one is written,
and at most 50 are kept. When the service cannot be reached, a draft on its way to Sentry waits up to
14 days. The list of the Crash reports and agent drafts that were sent keeps them for 90 days.

## Turning it off

- Usage data: on a computer, Settings › You › Usage data, then Don't send. On an iPhone, Settings ›
  Usage data, then Don't send.
- Crash reports: Settings › You › Reports, then Don't send under Crash reports. A report still
  waiting is then not sent.
- Agent drafts: Settings › You › Reports, then Don't allow under Agent drafts. Drafts in your Inbox
  are then no longer shown, and are not sent. One you had already filed yourself still goes.
- Send without asking: in the same place, Ask me first. A project's team can also turn it off for its
  members.

For Usage data, purlis then stops sending, and deletes from your device every ID, everything
waiting, what it counted and the list of what was sent. It keeps your no, which first times are done
with, the day it last sent and the last day it counted, so that nothing is told twice.

If `DO_NOT_TRACK` is set where purlis starts, no Usage data is sent, whatever you answered. It does
not stop Crash reports, which have their own choice.

## Seeing what was sent

Before you say yes, you can see an example of exactly what would be sent.

While you send Usage data, you can read what was sent on the device it left, exactly as it was sent,
in the same part of Settings.

Settings › You › Reports lists the Crash reports and agent drafts your computer sent, each exactly as
it was sent. The list stays when you say no.

## Having it deleted

To have Usage data that was already sent deleted, write to us with your device's ID, and the ID it
had before if it was replaced. The IDs are the only thing that finds it. Delete my data in Settings
shows them. Saying no deletes them from your device, and purlis offers them to you once more then,
until you close that offer or the window (on an iPhone, the app), whichever comes first.

A Crash report carries no ID of you or your device.

To be completed: whether and how a Crash report that was sent can be deleted.

An agent draft sent to Sentry carries no ID of you or your device either.

To be completed: whether and how an agent draft that was sent can be deleted.

To be completed: the address to write to.

## Complaining

You can complain to your data protection authority, the public body in your country that enforces
data protection law.

## When this changes

If the company, who receives the data, or what this notice says about the data changes, purlis stops
sending Usage data until you have answered again. Your answers about Crash reports and agent drafts
stay as you gave them, and you can change them in Settings.
