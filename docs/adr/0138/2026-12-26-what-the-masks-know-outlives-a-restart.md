# What the masks know outlives a restart, 2026-12-26

Amends
[ADR 0138](../0138-a-phones-conversation-is-built-from-what-purlis-hears-never-from-a-transcript.md)
and *What this costs* in
[its amendment of 2026-12-24](2026-12-24-a-phone-shows-chats-by-default.md), for #10390. The store it
adds has its tier in [`docs/plane-format.md`](../../plane-format.md), as
[ADR 0069](../0069-every-store-charter-writes-is-in-one-of-four-tiers.md) asks.

The masks knew only the values purlis had read since it started. A chat outlives the app's restart,
so its screen could hold a value from before it that the masks no longer knew, and a phone was shown
that text without its mask.

**The decision:** the app keeps what the masks know in one file on this machine, and reads it as it
starts. Where it cannot, a phone is not shown what a chat may have drawn before.

## What is kept

What `secrets::seen` holds in memory, and nothing more. Never a value, or a part of one.

- **Of each value the app read or stored:** its lengths (as written, and trimmed), the keyed digest
  of each, the keyed digest of each run of 8 bytes, and which vault it is of, as a keyed digest of
  the project and the vault's name.
- **Of each chat that told the app a value:** the digests kept of what it told, and how many bytes
  that was.
- **The time before which something may be unknown**, where there is one (below).

## Where, and under which key

- **`remembered/values` in purlis's data home**, 0600, beside `merge-queued` and the other stores of
  this machine. Machine, device-bound: never synced, never in a plane, and in no backup. No chat's
  sandbox reads or writes it.
- **Its key is derived from the seal's key** (`secrets::seal`), which is in the system keyring and
  which only the app reads. One derived key digests the values and another seals the file. It is
  the one item purlis has there for this, made now where nothing was sealed on the machine yet.
- **Not from the plane's `fingerprint.key`**, for three reasons:
  - The digests of overlapping runs say more together than the digest of a whole value does, so they
    are only as private as their key. `fingerprint.key` is a file on the same disk.
  - A backup carries `fingerprint.key` (ADR 0069 §5).
  - It is one project's, and what the masks know is the whole app's.
- **A copy of the file on another machine is of no use there.** That machine's keyring has another
  key, so the file does not hold and reads as unknown.

What this process learned before the file was open stays under the key made for the process, as
before. Both are searched.

## How it is written

- **On a change, by a thread of its own.** Values learned while one write runs go in the next one,
  together. Nothing is written as a text is masked. The app writes what is owed as it quits.
- **Whole or not at all**: a temp file, synced, then renamed over the last one (`rewrite::replace`).
- **The first line is a seal of the rest**, which is JSON with a version, `v`.
- **It is bounded.** What chats told keeps its bounds: 128 KiB of one chat, 512 KiB of all. Of the
  values the app read itself, the newest 4,096 are kept, and 512 KiB of them. A file past 64 MiB is not
  read; a full store writes less.

## How long an entry lives

- **What a chat told** goes as it did: what closed chats told is kept while there is room, of 64 of
  them at most, the first that began to tell going first. After a restart every chat in the file
  counts as closed, since a chat taken back tells under a new teller.
- **A value the app read** stays until it is past the bounds, or its vault is removed.
- **A value that was changed in its vault stays.** The old one is still on the screens it was drawn
  on, and may still be good elsewhere. The new one is remembered as it is stored.
- **A removed vault's entries are taken out of the file**: at once where the app removes it, and as
  the project is next opened where a `purlis` command did. A value another vault holds too stays for
  that one. The app that is running masks them until it quits, and after that they are masked no
  more. What a chat told does not say which vault it is of, so it goes by its chat.

## Where something is unknown

A file that cannot be used is taken as an empty one, and the file then says **from when**: whatever
chat began before that time may have drawn a value the masks do not know. A chat's own id says when
it began (ADR 0066), and a chat with no id is taken as one from before. A chat that **Resume** started
from a session record shows the conversation of the chat that wrote it, so it counts from when that one
began. Only that one step is followed: a chat resumed from one that was itself resumed counts from
the nearer of the two, and a record that names no chat id gives no earlier time.

**Of such a chat a phone is not shown** its screen, its history, its report or its changes, and it
says to open the chat on the computer. The line a list shows of it is a mask. **Its conversation is
still shown**: it is only what purlis heard since it started. So no chat is withheld whole, as the
operator ruled, and a chat begun since is not touched. It lasts until the chat is closed, over later
restarts too.

| What happens | What it does |
|---|---|
| No file: the first start with this version, or it was deleted | Unknown from this start |
| Another key, a changed or cut file, one too large, or of another version | Unknown from this start, and the file is replaced |
| The seal's key cannot be read: the keyring is locked, say | Unknown from this start until it is read. It is tried again, 5 seconds to 5 minutes apart, and the file is left as it is |
| No keyring on this machine, or no data home | Unknown from each start. Nothing is written |
| The app learned a value before the file was open | Kept in memory for this run. The file says unknown from then |
| A value goes past the bounds | Masked until the app quits. The file says unknown from then |
| A write fails | The file is deleted, so the next start does not take an old one as whole. It is tried again after 30 seconds, and as the app quits |
| The app is stopped between a value learned and its write | The next start does not know that value. The write starts at once, so this is a moment |
| The person makes a new seal key | As another key, at the next start |

## What this costs

- **A search goes over a text twice** where the app learned values before the file was open, and once
  otherwise. No file is read and no keyring is asked as a text is masked.
- **The first start with this version** has no file, so chats already open then have their screens on
  the computer only, until they are closed.
- The masks still know only what purlis read, and what has a credential's shape.

## Weighed and not taken

- **Reading the vaults again at each start.** It could ask the person at a launch, and it does not
  find a value that was changed since.
- **Keeping the values themselves, encrypted.** The masks do not need them.
- **An anchor in the keyring that says a file was once here**, to tell a first start from a deleted
  file. An item under the seal's service changes how a lost seal key is told, for one start's gain.
