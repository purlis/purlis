# What the masks know outlives a restart, 2026-12-26

Amends
[ADR 0138](../0138-a-phones-conversation-is-built-from-what-purlis-hears-never-from-a-transcript.md)
and *What this costs* in
[its amendment of 2026-12-24](2026-12-24-a-phone-shows-chats-by-default.md), for #10390. The store it
adds has its tier in [`docs/plane-format.md`](../../plane-format.md), as
[ADR 0069](../0069-every-store-charter-writes-is-in-one-of-four-tiers.md) asks.

The masks knew the values purlis had read since it started. A chat outlives the app's restart, and
what it showed before is to be masked after it as it was.

**The decision:** the app keeps what the masks know in one file on this machine, and reads it as it
starts. Where it is unsure, a phone is shown less.

## What is kept

What `secrets::seen` holds in memory. Never a value, or a part of one.

- **Of each value the app read or stored:** its lengths (as written, and trimmed), the keyed digest
  of each, and the keyed digest of each run of 8 bytes.
- **Of each chat that told the app a value:** the digests kept of what it told, how many bytes that
  was, and whether the chat was closed.
- **The time before which something may be unknown**, where there is one (below), and the ids of the
  chats the app saw begin since.

## Where, and under which key

- **`remembered/values` in purlis's data home**, 0600, beside the other stores of this machine.
  Machine and device-bound, and it cannot be rebuilt whole, so it is not marked rebuildable: never
  synced and never in a plane, and a backup may carry it. No chat's sandbox reads or writes it.
- **Its keys are derived from the seal's key** (`secrets::seal`), in the system keyring. One derived
  key digests the values and another seals the file. The key is of this machine, as the file is, and
  of the whole app, as what the masks know is.
- **On macOS alone.** There the keyring holds an item to the program that made it
  (`keyhold::OWNERS_MATTER`), and the file's keys and its epoch are such items. On Linux and Windows
  the app writes no file, and each start is as one with no file: of the chats from before it, a phone
  is shown the conversation.
- **The last write is the one that is read.** The file has an epoch, a random number, and an item in
  the keyring, under a service of its own (`purlis-remembered`), names it. A file of another epoch is
  taken as empty. A random number, and not a counter, so one made after the item was lost is never one
  used before.
- **The epoch is new where more is known or more is unknown** than the file says. A write that only
  says a chat closed or began keeps the one there is, and asks the keyring nothing: the file before it
  shows a phone no more than it does.
- **The item holds a digest of the epoch under the file's key**, which only the app makes. The file
  does not say what the item is to hold.
- **The item is read only where it is proven the app's**, by the check the seal's key has
  (`keyhold::owned_here`), once at each start. Any other is as none, and the file is taken as empty.
- **The item moves on as a value is learned**, with the mark (below) and not with the write: it names
  the epoch the next write will have, and then the one the file has. So from that moment the file is
  not the last one. With its mark it is read, and what came before is unknown. Without the mark it is
  taken as empty. The item is first and the mark second, so an app stopped between the two leaves a
  file that is taken as empty. The write that follows asks the keyring nothing more.
- **Where the keyring does not take the change, the file is removed**, as the item still names it as
  the last one. The app knows all of it until it quits, and writes it whole once the keyring takes an
  epoch. An app stopped before that starts as one with no file. A file that cannot be removed stays
  marked, and that is tried again as the next value is learned and with each write.
- **The masks do not wait for the keyring.** They know a value as soon as it is learned. What learned it
  waits until the item and the mark say so.
- **The item is changed in its place.** There is no moment without it. It is made anew only where the
  start did not prove one its own.

What this process learned before the file was open stays under the key made for the process, as
before. Both are searched.

## How it is written

- **On a change, by a thread of its own, once a second at most, and 256 KiB a second over time.**
  After a write the next waits a second for each 256 KiB it had: 44 seconds after a full file. The
  first write after a quiet time waits for nothing. What is learned in between goes in the next write,
  together. Nothing is written as a text is masked. The app writes what is owed as it quits.
- **Whole or not at all**: a temp file, synced, then renamed over the last one (`rewrite::replace`).
- **What is learned is marked until it is written.** An empty file, `remembered/unwritten`, is made as
  a value is learned, before what learned it goes on, and goes once a write that holds the value has
  landed. It and its folder are synced to the disk before the value counts as learned, so it is there
  after a power cut too. A start that finds it reads the file, and takes what came before that start as
  unknown.
- **It is bounded.** Of the values the app read itself the newest 4,096 are written, and 131,072
  digests of them; of what chats told, 131,072 digests, those of the chats that are open first. A
  digest is 43 bytes of the file, so **a full one has about 11 MiB**. What chats told keeps its bounds
  in memory too: 128 KiB of one chat, 512 KiB of all. A file is read to 16 MiB and one byte at most,
  and one that has that byte is not used.

## How long an entry lives

- **What a closed chat told** is kept while there is room, of 64 of them at most, the first that began
  to tell going first. Since [the amendment of
  2026-12-31](2026-12-31-what-makes-room-marks-the-chats-it-reached.md) two of them are kept as one past 64,
  one goes only where its bytes have no room, and it says which goes first.
- **What a chat told that was open as the app quit** is kept apart from those after the restart, as
  its screen may be shown again. No chat closed since takes its place. It makes room last, after every
  closed one, and of 256 such chats at most. Where one does, what came before is unknown from then.
  Since the amendment of 2026-12-31 the chats it reached are marked instead, and every chat there is where
  those are not all known; and past 256 two are kept as one.
- **A value the app read** stays until it is past the bounds. One changed in its vault stays, and so
  does one whose vault was removed: it is still on the screens it was drawn on.

## Where something is unknown

A file that cannot be used is taken as an empty one, and the file then says **from when**: whatever
chat began before that time may have drawn a value the masks do not know.

**When a chat began** is read from its id (ADR 0066). A chat that **Resume** started from a session
record goes on from the chat that wrote it, and that one may have been resumed too, so each is
followed back to the first, in the records of the chats that are open, of those that closed and of the
tasks. The earliest counts. A chat is taken as one from before where that cannot be told: it has no
id, its own arguments name a session, or one of the chats it goes on from has no record. A Resume from
a record that names no chat is kept as such (`chats[].resumed_from` is 26 zeros).

**A chat is from before unless the app saw it begin since, whatever the clock says.** An id's time is
the clock's as it was made, and a clock may have been set anew since. So while something is unknown the
file keeps the id of each chat the app starts, the newest 4,096. Every other chat is one from before by
that fact: one put back at this start or at a later one, and one known from its record alone that a
resumed chat goes on from. Where something more becomes unknown, those ids are let go of, as those
chats began before it too.

**Of such a chat a phone is shown its conversation**, which is what purlis heard since it started,
masked by what the masks know now. Its screen, its history, its report and its changes say to open the
chat on the computer. **Its asks are a mask**, with their choices in purlis's own words: a phone may
deny one, and one is allowed in the window. So no chat is withheld whole, as the operator ruled, and a
chat begun since is not touched. It lasts until the chat is closed, over later restarts too. A way
back from it is #10585.

**Ruled 2026-12-26: an entry heard since the start is shown.** In the conversation of a chat from
before, what purlis heard since it started is shown masked by what is known now, and is not a mask
alone. The line a list shows of the chat follows the same rule: the masked text where this process heard
it, and a mask alone where an earlier one did.

| What happens | What it does |
|---|---|
| No file, as on the first start with this version | Unknown from this start |
| Another key, another epoch, a changed or cut file, one too large, or of another version | Unknown from this start, and the file is replaced |
| The keyring's item is not proven the app's | As a file of another epoch |
| The seal's key cannot be read: the keyring is locked, say | Unknown from this start until it is read. It is tried again, 5 seconds to 5 minutes apart, and the file is left as it is |
| Linux, Windows, or no data home | Unknown from each start. Nothing is written |
| The app learned a value before the file was open | Masked until the app quits. The next start says unknown from then |
| A value goes past the bounds | Masked until the app quits. The next start says unknown from then |
| The keyring does not take the next epoch | The file is removed, so a start before the next write is as one with no file. The keyring is asked again by the write, each 30 seconds, and as the app quits, and the file is then written whole |
| A write fails | What was learned stays marked. It is tried again after 30 seconds, and as the app quits |
| The app starts and finds the mark | Unknown from this start |
| The mark is gone, and the file is behind what was learned | As a file of another epoch |
| The clock was set anew, before the start or between runs | As with any other clock: a chat the app did not see begin since is from before |
| The person makes a new seal key | As another key, at the next start |

## What this costs

- **A search goes over a text twice** where the app learned values before the file was open, and once
  otherwise. No file is read and no keyring is asked as a text is masked.
- **The first start with this version** has no file, so chats already open then have their screens on
  the computer only, until they are closed. On Linux and Windows this is so of each start.
- **The keyring's item is changed where the epoch is**, once for each write that says more, and proven
  once at each start.
- **The first value learned after a write waits for the disk and the keyring**, as the mark is synced
  and the item moves on. The next ones, until a write begins, do not. No mask waits for either.
- **While values are learned without a pause and the file is large, up to 44 seconds of them are marked
  and not written.** An app stopped then says at its next start that what came before is unknown.
- The masks know what purlis read, and what has a credential's shape.

## Weighed and not taken

- **Reading the vaults again at each start.** It could ask the person at a launch, and it does not
  find a value that was changed since.
- **Keeping the values themselves, encrypted.** The masks do not need them.
- **Taking a removed vault's values out of the file.** What it held may still be on a screen, so it is
  masked as long as any value is.
- **A file on Linux and Windows under the key they have.** It waits for a keyring there that holds an
  item to one program.
