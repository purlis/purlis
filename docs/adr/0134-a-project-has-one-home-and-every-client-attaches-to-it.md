# A project has one home, and every client attaches to it

**Decided 2026-12-16** by the operator, in the design of the phone inbox (#9754, milestone M82).
This record is accepted when the pull request that adds it is merged. It builds on
[ADR 0068](0068-a-chat-lives-in-charterd-and-the-app-is-its-client.md) (the session host) and
amends it
([2026-12-17](0068/2026-12-17-the-host-is-a-projects-home-and-a-phone-has-a-scope-of-its-own.md)).
The spec is [`docs/phone-inbox.md`](../phone-inbox.md). The words **home**, **client**, **runner**
and **relay** are in [`CONTEXT.md`](../../CONTEXT.md).

It covers what the first milestone needs. A home on a server, a relay, and moving a home are later
work, each with a record of its own.

## Where purlis is today

The session host runs every chat of a device, and the window is its client. The window is more than
a client: it decides asks, dispatch and policy, keeps what has been seen or snoozed, and reads the
project's files itself. A second client attached beside it would find a host that runs chats and
cannot answer for them.

## The decision

### 1. One home

A **home** is the session host in charge of a project: it holds what waits on the person, takes the
answers, and says what each chat is doing. It is one per OS user per device, as the session host
is, and it may be the home of many projects. A project, as one person has it on one machine, has
one home.

Homes never talk to each other. A home never moves by itself: there is no failover and no automatic
switch to another machine. In the first milestone the home is the person's computer.

A home belongs to one person in this record; sharing a home is later work. Teammates who work in the same project each have their own home, and
their work meets through the project's git remote, as today. A phone is paired with a home, and
shows that home's chats and no other's.

A **runner** runs chats for a home and is not one: a client never attaches to a runner.

### 2. Every client attaches to the home

A **client** shows a home and asks it to act: the window, and now a phone. It holds no truth of its
own. What it shows, it was told by the home, and what it changes, the home changes. So the asks and
their answers, and what has been seen or snoozed and whether the person is away, move into
the home (#9756, #9757).

A client on another machine reads nothing but what the home answers: no such client reads the
project's files. The window, which is on the home's machine, moves to reading through the home a
screen at a time.

A client on another device speaks one public, versioned protocol, made for clients and not shaped
around the window's commands; the window moves to it a screen at a time. It is decided in a record
of its own (#9755).

### 3. Each kind of client has its own rights, and the home holds them

A client on another device has a key of its own and the rights of its kind. It is listed and can be
removed, and removing it ends its connection. Every command records the person and the device.

A phone may see what waits, read, allow once, deny, reply, send a message, stop a chat, start
one by name, and mark what waits as seen or snoozed. It may not open a shell, type into a terminal, read or fill a secret, change a setting
or a rule, or re-arm. The home refuses these, whatever the client draws.

### 4. A home listens only when the person turns it on

A home opens no network address by default. For the phone inbox the person turns on a direct route
on their private network (#9759): encrypted, both ends proved by pinned keys before anything else
is read, and out of reach of a sandboxed chat.

## Consequences

- What the window decides today has to move into the home, starting with what a phone acts on.
  #2226 and #2244 are the same move for a window that is closed.
- A phone works only while the home is on and reachable. Asleep, the phone says so.
- A paired phone is a paired device for ADR 0068 §2 (X24), so the host becomes a login item and
  quitting the window no longer ends the chats.
- A person with clones of one project on two computers has two homes with separate chats. Nothing
  merges them.
- Notifications need a service purlis runs, which ADR 0083 and ADR 0078 must allow first (#9767).

## Rejected

- **Equal peer hosts a client may attach to.** Two authorities to merge, and two places an answer
  may land.
- **A home that moves or fails over by itself.** The person chooses where their chats are.
- **A phone that talks to runners while the home is asleep.** A phone is paired with a home, never
  with a runner.
- **A separate native phone app.** A second interface to build and keep in step.

## Amendments

The amendments to this decision are files of their own in [`0134/`](0134/), one per
amendment, named `<yyyy-mm-dd>-<slug>.md`. A new amendment is a new file there and never a
section added to this record, so two pull requests that amend it do not touch the same lines
(#1982).
