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
- **The time before which something may be unknown**, where there is one (below).

## Where, and under which key

- **`remembered/values` in purlis's data home**, 0600, beside the other stores of this machine.
  Machine, device-bound, not rebuildable: never synced, never in a plane, and in no backup. No chat's
  sandbox reads or writes it.
- **Its keys are derived from the seal's key** (`secrets::seal`), in the system keyring. One derived
  key digests the values and another seals the file. The key is of this machine, as the file is, and
  of the whole app, as what the masks know is.
- **On macOS alone.** There the keyring holds an item to the program that made it
  (`keyhold::OWNERS_MATTER`), and the file's keys and its epoch are such items. On Linux and Windows
  the app writes no file, and each start is as one with no file: of the chats from before it, a phone
  is shown the conversation.
- **The last write is the one that is read.** Each write has an epoch of its own, a random number
  that is in the file and in the keyring, in an item under a service of its own
  (`purlis-remembered`). The keyring has it first, then the file is written. A file of another epoch
  is taken as empty. A random number, and not a counter, so one made after the item was lost is never
  one used before.

What this process learned before the file was open stays under the key made for the process, as
before. Both are searched.

## How it is written

- **On a change, by a thread of its own, once a second at most.** What is learned in between goes in
  the next write, together. Nothing is written as a text is masked. The app writes what is owed as it
  quits.
- **Whole or not at all**: a temp file, synced, then renamed over the last one (`rewrite::replace`).
- **What is learned is marked until it is written.** An empty file, `remembered/unwritten`, is made as
  a value is learned, before the masks are asked again, and goes once a write that holds the value has
  landed. A start that finds it reads the file, and takes what came before that start as unknown. The
  mark is not synced to the disk, so one made in the last moments before the machine loses power may
  not be there.
- **It is bounded.** Of the values the app read itself the newest 4,096 are written, and 131,072
  digests of them; of what chats told, 131,072 digests, those of the chats that are open first. A
  digest is 43 bytes of the file, so **a full one has about 11 MiB**. What chats told keeps its bounds
  in memory too: 128 KiB of one chat, 512 KiB of all. A file past 16 MiB is not read.

## How long an entry lives

- **What a closed chat told** is kept while there is room, of 64 of them at most, the first that began
  to tell going first.
- **What a chat told that was open as the app quit** is kept apart from those after the restart, as
  its screen may be shown again. No chat closed since takes its place. It makes room last, after every
  closed one, and of 256 such chats at most. Where one does, what came before is unknown from then.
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

**Of such a chat a phone is shown its conversation**, which is what purlis heard since it started,
masked by what the masks know now. Its screen, its history, its report and its changes say to open the
chat on the computer, and the line a list shows of it is a mask. **Its asks are a mask too**, with
their choices in purlis's own words: a phone may deny one, and one is allowed in the window. So no chat
is withheld whole, as the operator ruled, and a chat begun since is not touched. It lasts until the
chat is closed, over later restarts too.

| What happens | What it does |
|---|---|
| No file, as on the first start with this version | Unknown from this start |
| Another key, another epoch, a changed or cut file, one too large, or of another version | Unknown from this start, and the file is replaced |
| The seal's key cannot be read: the keyring is locked, say | Unknown from this start until it is read. It is tried again, 5 seconds to 5 minutes apart, and the file is left as it is |
| Linux, Windows, or no data home | Unknown from each start. Nothing is written |
| The app learned a value before the file was open | Masked until the app quits. The next start says unknown from then |
| A value goes past the bounds | Masked until the app quits. The next start says unknown from then |
| The keyring does not take the epoch, or a write fails | What was learned stays marked. It is tried again after 30 seconds, and as the app quits |
| The app is stopped between a value learned and its write | The next start finds the mark, and says unknown from then |
| The person makes a new seal key | As another key, at the next start |

## What this costs

- **A search goes over a text twice** where the app learned values before the file was open, and once
  otherwise. No file is read and no keyring is asked as a text is masked.
- **The first start with this version** has no file, so chats already open then have their screens on
  the computer only, until they are closed. On Linux and Windows this is so of each start.
- **The keyring's item is written with each write of the file**, once a second at most.
- The masks know what purlis read, and what has a credential's shape.

## Left open

**What a chat from before says again in its conversation.** An entry heard since the start is masked by
what the masks know now, and it may repeat something from before that start. It cannot be told which
entry does, and holding back every entry would withhold the chat whole, which the operator ruled out.
It is shown as any entry is, until that is ruled on.

## Weighed and not taken

- **Reading the vaults again at each start.** It could ask the person at a launch, and it does not
  find a value that was changed since.
- **Keeping the values themselves, encrypted.** The masks do not need them.
- **Taking a removed vault's values out of the file.** What it held may still be on a screen, so it is
  masked as long as any value is.
- **A file on Linux and Windows under the key they have.** It waits for a keyring there that holds an
  item to one program.
