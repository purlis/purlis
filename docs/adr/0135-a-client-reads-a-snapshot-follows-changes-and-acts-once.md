# A client reads a snapshot, follows changes from a cursor, and acts once

Status: **accepted** (2026-12-17) by the operator. #9755, milestone M82 (Phone
inbox). It adds a protocol beside the two of
[ADR 0068](0068-a-chat-lives-in-charterd-and-the-app-is-its-client.md) §4. Nothing here changes
code.

The words **home**, **client**, **runner** and **relay** are ADR 0134's (#9754). This record uses
them and defines none of them.

## Where purlis is today

- **The session protocol** (ADR 0068 §4) is public and versioned. It is shaped for the desktop
  window, runners and the terminal: views of terminals, starts composed above the host's seam,
  sandbox confinements, browsers, code transfer. A host speaks its own major version and the one
  before it.
- **The UI RPC** is private to the window and changes with the app.
- **A subscription** follows the event log from a cursor, a map from device id to `seq`
  ([ADR 0066](0066-a-chat-is-a-ulid-a-run-is-a-stretch-of-its-conversation-and-a-device-is-random.md)).
  The event log says what happened. It does not say what waits on the person now.
- **The asks** are a registry with one rule: one answer per ask, and the first wins
  (`purlis_core::harness::asks`). The window reads them as a list derived from the sources that
  wait, and several kinds of answer on a row carry a digest of what the row showed.
- **The session host holds no asks yet** (#9756), and keeps nothing about what the person has
  seen, snoozed or quieted (#9757).

A phone cannot be served by either protocol as it stands. It updates on a store's schedule and
not with the home, loses its connection many times a day, and must never act twice because a
reply was lost.

## The decision

**Clients get a small protocol of their own. A client reads a snapshot at a revision, follows
changes from a cursor, and acts with an id it made. An answer names the ask and what was shown.
The first answer wins.**

### 1. A protocol of its own, on the same link

- **It has its own version number and its own closed set of messages.** A change to the session
  protocol does not move it, and a client is never sent a session protocol frame.
- **It runs inside what already carries the other protocols:** the version hello (with its own
  magic, so neither protocol can be mistaken for the other), the authenticated and encrypted
  link of [ADR 0078](0078-a-runner-is-charterd-behind-a-connector-and-charters-own-keys-say-who-is-on-the-link.md)
  §3, and any ordered byte stream. No new framing and no new cryptography.
- **A client is admitted as a scope that carries this protocol and nothing else.** The scope and
  each device's key are #9758. The route is #9759 and later records. The scope is fixed by the
  key pinned at pairing, never by which magic a peer opens with.
- **The link's own version and its hello carry the same promise to a client as §7.** The hello
  and its refusal are outside every major and never change shape.
- **This amends two tables.** The new scope joins those of ADR 0068 §5, and it lets a device
  that is not the window answer. ADR 0078 §4 gains a link on which a home answers a client;
  a client is never trusted as the window is.
- **Its types live in a crate of their own**, which generates the TypeScript the interface uses.
  Recorded frames of every supported major are replayed in CI, as the session protocol's are.
- **The window keeps the session protocol and the UI RPC.** It moves to this protocol screen by
  screen, as the home comes to hold what a screen shows.

### 2. The snapshot and the revision

A **snapshot** is what a client needs to draw its first screen: the chats and each one's state,
the open asks, the finished work not yet seen, and the person's marks (seen, snoozed, quiet,
away). It holds summaries. A report, a diff, a chat's masked screen and anything else long is
**read** by id when the client shows it.

The snapshot carries:

- the home's **epoch**, a random id made each time the session host starts, which an upgrade
  that hands its state over (ADR 0068 §7) keeps;
- the **revision**, a number that goes up by one with each change to anything a snapshot holds;
- the home's time, so a client never compares its own clock with the home's.

The revision is not the event log's `seq`. The view is derived from what waits now, so it needs
no new store, and a client never rebuilds state from events. A chat or message that an action
made carries that action's id.

### 3. Following from a cursor

A **cursor** is the home's device id, the epoch and the revision. A client that follows sends its
cursor. The home sends each later change in order, each saying which item it sets or removes and
the revision it brings the client to, and keeps the stream open. On a quiet stream it still
sends its time at a steady interval, so what a client last saw is recent.

**Where the home cannot continue from a cursor, it says so and sends a new snapshot:** another
epoch, changes older than those it still holds in memory, or a cursor ahead of its own revision.
An upgrade handover carries the revision and the changes held, or the new host makes a new
epoch. A client never has a silent gap and
never guesses which case it is in. A client that draws a new snapshot replaces what it had,
rather than merging into it.

### 4. Acting once

The actions are a closed list: **answer** an ask, **send** a chat a message, **stop** a chat,
**start** a chat, and **mark** (seen, snooze, quiet). No action composes a program or an
environment, types into a terminal, reads or fills a secret, changes a setting or a rule, or
re-arms after a stop.

- **Every action carries an id the client made** (a ULID), and keeps it for every retry. An id
  sent again with different words is refused, and the id's kept outcome stays.
- **Every action names what it acts on as the client saw it.** An answer names its ask and what
  was shown (§5). A stop names the chat and its run, so a late stop never ends a later run. A
  start names a stopped chat and the run it saw ended, or a workspace and a persona, and the
  home composes the program. A send names the chat, its run and the last turn the client saw: a
  chat that has had a turn since is told *changed*, and nothing is delivered. A mark names the
  item and its digest. While the kill switch is thrown, a start is refused.
- **A message goes into the chat in order, only where the chat takes a message.** It never
  answers a prompt, and a chat in a state that cannot take one refuses it. Until the chat takes
  it, its state is *waiting to be delivered*. For a send, *done* means queued: how it ended,
  delivered or dropped and why, is an item in the snapshot under the action's id. A host
  restart drops what still waits and says so.
- **The home answers each action with one outcome**, and keeps it under the device and the id. A
  repeat gets the same outcome and does nothing.
- **The home writes the id to disk, durably, before it acts.** If the host dies between the two, a repeat answers
  *not known*: look before sending it again. An action is done at most once, never twice.
- **An action carries the home's time of the last thing the client had seen when the person
  made it.** One older than **24 hours** is refused as *too old*. **An Allow is never queued:** one
  with no outcome after **5 minutes** is dropped by the client, and the home refuses an Allow older
  than that as *too old*. The home keeps each id and
  outcome for **7 days**, so a forgotten id can never be run again.

The kept outcomes are a new store in the **Machine** tier, device-bound and not rebuildable
([ADR 0069](0069-every-store-charter-writes-is-in-one-of-four-tiers.md)). They hold ids, kinds,
outcomes, times and a keyed digest of each action's words, never an answer's or a message's
text. `docs/plane-format.md` records it in the change that writes it. **The store has an id of
its own**, made when the store is made and sent in the snapshot. An action names it, and a home
whose store has another id answers *not known* and does nothing, so a home restored or moved
never runs a queued action twice.

**Every outcome is of one of three classes:** done, nothing done, or not known. A client that
does not know an outcome still reads its class. **A home refuses an action whose kind or field
it does not know,** rather than ignoring the field.

| Outcome | What the client is told |
|---|---|
| done | it was carried out, or, for a message, taken for delivery |
| answered elsewhere | another answer was first, and from which device |
| changed | what the ask would do is no longer what was shown, with the ask as it is now |
| gone | the ask was withdrawn, or the chat or run has ended |
| kept for the retry | the ask had timed out: the answer applies when the chat asks the same again |
| too old | made more than 24 hours ago (5 minutes for an Allow): nothing was done |
| refused | this client may not do it, or the home cannot, and why |
| not known | the home stopped while doing it |

### 5. An answer is bound to the ask and to what was shown

- **The home writes what an ask shows**: the chat, what would happen, the choices, the risk, the
  deadline, and a **digest** over all of it that changes when any of it does. The client sends
  the digest back as it got it and never computes one.
- **An answer lands only while the ask is open and the digest still matches.** Otherwise the
  client is told *changed* or *gone* and nothing happens.
- **The home enforces every rule of this section and of §7 itself**, from the scope, the minor
  agreed in the hello and what it sent that device. An ask kind is a client's to answer only
  where this protocol lists it: a new kind is seen only until it is listed. An Allow that comes
  sooner than the settle time after the home sent that ask to that device is refused.
- **A Deny also lands on the ask that replaced the one it names**, so a chat that asks again
  cannot make every Deny *changed*.
- **Removing a device ends its open streams at once and refuses its actions.** An action is
  authorised when it is carried out, not when it was made. Every action is recorded with the
  device that made it.
- **The first answer wins**, from whichever client or the window, as the registry already
  decides. Every later one is told *answered elsewhere*, and each client that follows sees the
  ask close.
- **A phone asks for its own unlock before an Allow, a start or a send.**
- **Quiet is the client's own.** It holds back that device's notifications and no other's. Seen and
  snoozed are kept by the home and shared by every client.
- **A client is offered only one-time choices:** allow once, deny, or a reply. It is never
  offered a choice that keeps a rule or widens a scope.
- **Allow is offered only where the client was sent the whole of what it allows** and draws it
  all. A line too long to send whole has no Allow. Deny stays.
- **Some asks a client only sees.** One that elicits a secret, a run grant for a vault, and any
  other whose answer is the window's alone are listed with *Answer on your computer*. An Allow
  on an edit is one of these until a client can draw the whole change.
- **A reply to a chat's question is a client's too,** where it was sent the whole question and
  every choice. Today the registry takes that answer from the window alone; this record widens
  it to a client that draws as much.
- **The settle guard holds on every client** (#1695, `docs/ui-primitives.md`): an Allow pressed
  just after its row was drawn or moved does nothing. No notification
  has an Allow or a Deny ([ADR 0121](0121-attention-what-waits-on-you-reaches-you-and-nothing-else-interrupts.md) §12).

### 6. What resumes after a lost connection

**The home keeps nothing for a connection.** What it keeps, it keeps for a device and an action
id, so a client may come back by another route and lose nothing.

| What | After a reconnect |
|---|---|
| the view | the changes since the client's cursor, or a new snapshot, said as such |
| an action with no outcome yet | the client sends it again with the same id, and gets the first one's outcome |
| an action made with no connection, never an Allow | sent when one comes, refused if more than 24 hours old, or if what it names has gone |
| a read in progress (a report, a diff, a screen) | not resumed: asked again |
| following | not resumed by itself: the client sends its cursor again |

A client with no connection may show its last snapshot, marked with the time it is from, and
offers no Allow on it. The push that wakes a client carries no content: the client follows from
its cursor and writes the notification itself, or shows a general line where it cannot.

### 7. How long an older client keeps working

- **Within a major version, every client keeps working, whatever its minor.** A minor only adds:
  fields an old client ignores, and kinds of item it skips or shows as *Answer on your computer*.
- **An old client never allows what it cannot draw.** Each ask says the lowest minor that draws
  it whole, and a client below it is offered Deny and no Allow.
- **A new major keeps the one before it for at least 12 months** from the first release that
  speaks the new one, and a home always speaks at least the two newest majors. A client does the
  same for an older home.
- **Past that, the connection is refused in words** that say which side to update.
- **A security fix may end an older version sooner**, refused in the same words.

## What this costs

- A third protocol to version and test. It is kept small by the closed list of actions.
- The home must hold the asks and the person's marks before a client can be served (#9756,
  #9757).
- One more store, and a write before each action.
- After a restart of the session host, every client draws a new snapshot.
- An action whose host died in the middle is left to the person to check.
- Keeping two majors for a year means old code stays in the home for that long.

## What was rejected

- **The session protocol with a narrower scope.** It is shaped around the window, its 1.x
  surface is large, and it moves at the desktop's pace. A store app would be held to all of it.
- **The UI RPC over the link.** It is private, of one build with the app, and hundreds of
  commands wide.
- **The event log as the client's state.** A client would need every rule that derives state
  from events, and each change to one would break old clients.
- **A revision kept on disk.** It saves one snapshot per host restart and adds a store that
  must never disagree with what it is derived from.
- **HTTP, gRPC or a CRDT.** The link already gives an ordered, authenticated stream to a single
  authority. Nothing here needs a second stack or a merge of two truths.
- **Retrying without ids, relying on each action being harmless twice.** A message sent twice
  and a chat started twice are not.
- **Last answer wins.** An answer a chat has acted on cannot be taken back.

## What builds on this

| Where | What |
|---|---|
| #9756 | the session host holds the asks, their digests and their answers |
| #9757 | the seen, snoozed, quiet and away marks in the home |
| #9758 | the scope a client is admitted as, and its device key |
| #9759 | a direct route |
| #9766 | a client's queue of actions made with no connection |

## Amendments

Each is a file of its own, by its date, in [`0135/`](0135/).
