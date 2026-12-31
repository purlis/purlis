# Making the phone feel instant

An audit of the phone's path on 2026-12-24 (`main` at 5ad7ee8fcc, client protocol 1.6), and a plan.
It decides nothing by itself: what changes a protocol or a privacy rule needs an amendment to its
record, and the tickets say which do.

## In short

- **The network is not the slow part. Timers and masks are.** A finished reply waits on three timers
  before the phone reads it. On the computer, a full page of conversation takes about 1 ms to mask
  when purlis has handed out no secrets, and 50 to 260 ms when it has handed out 5 to 60.
- **The same text is masked again on every read**, and a phone with a running chat open reads every
  5 seconds.
- **The phone forgets a chat when the person leaves it**, so opening it again waits for the network.
- **A send locks the box** until the chat's hook has taken the message, which can take 15 seconds.
- **The base is sound.** One ordered, encrypted link carries many requests at once, the view resumes
  from a cursor, every action has an id and lands at most once, and the terminal screen is already
  pushed. What is missing is the same push for a conversation.

Do first: keep masked entries (#10349), keep conversations in the page's memory (#10350), and rule on
the follow frame (#10351) before more is built on polling.

## 1. The path today

```text
page (web view)  ->  Swift  ->  Rust bridge  ==link==>  session host  ->  window  ->  turn record
                                                                                      masks
```

**The link** is TCP, a WebSocket (binary messages, no compression, no extensions), Noise `XK`, then
the client protocol: a length and JSON, sealed in frames of at most 16 KiB. Reads and actions carry
ids, so several are open at once, but answers share one ordered stream: a large answer is written
whole, and everything behind it waits. The home sets `TCP_NODELAY`; the phone does not say.

**There is no relay today.** The phone reaches the computer directly on one chosen private network
(port 47810, ADR 0136). A relay would carry the same sealed link and see none of it. For speed, all
that matters is that it adds distance, so each round trip saved now is worth more later.

### One read

| Hop | What happens | Network round trips | Timer or wait |
|---|---|---|---|
| Page (`talk.ts`) | Decides to read | 0 | 5 s poll while the chat runs; 1.5 s between automatic reads; every third poll reads again each page with an open entry |
| Page to Swift to Rust | A message with a promise, then JSON | 0 | All on the app's main thread |
| Link | Sealed and sent | 1 for each read | A refresh that finds something reads until a page comes back empty, so at least 2 |
| Host (`of_phone_reads.rs`) | Checks the phone, takes one of **two read slots for each phone** (a third is refused), hands the read to the window | 0; one local hop each way | Given up after 20 s |
| Window (`phonereads.rs`) | Checks that the chat may be read, takes the page under the ledger's lock, **masks every entry again**, serialises it to measure it | 0 | None; the cost is CPU (section 4) |
| Back | JSON decoded and encoded again by the host, sealed, opened, handed to the page as text | (counted above) | None |

### How a reply reaches the phone

| Step | Waits |
|---|---|
| The harness ends its turn and its `Stop` hook reaches the turn record | None. Nothing of a reply is in the record before this |
| The window notices that its summary moved | up to **2 s** (`SUMMARY_LOOKED_EVERY`); it rebuilds and masks the whole summary to find out |
| The host notices that its view moved | up to **1 s** (`LOOKED_EVERY`); it rebuilds the whole view for each phone |
| The phone hears of it and reads | up to **1.5 s** since its last read, then 2 round trips |

By these timers it is 1.5 s on average and 4.5 s at worst, plus the reads and masks; the 5 s poll
sometimes gets there first. This is worked out from the code and has not been measured.

### One send

1. The person unlocks. The phone signs the action, which has an id of its own (a ULID).
2. One trip to the home. The host writes the id to disk before it acts.
3. The window puts the message in the turn record, types purlis's own line into the chat, and looks
   every 100 ms for the chat's hook to take the message, for up to **15 s**.
4. Only then is `done` sent. Until then the box is locked, and the conversation doesn't show the
   message.

### One connection

About **7 round trips** before the first view: TCP, the WebSocket upgrade, the link's hello, the
Noise handshake, the device's proof, the protocol's hello, and the follow. At 5 ms each that is
35 ms, and at 80 ms it is 560 ms. The link is closed as soon as the app leaves the front, so a glance at
another app costs all of them again.

## 2. What it should be, and what is there

| Practice | Today | What is missing | Cost |
|---|---|---|---|
| **Changes pushed from a cursor** | **There for the list** of chats and asks (`Follow`, epoch and revision). There for a terminal screen (1.6) | A conversation is polled | Large: an amendment, a minor version, both ends |
| **Sequence number, resume after a gap** | **Partly.** Entries have ids in order, but one that changes in place keeps its id and nothing counts the change | A counter for each conversation, and an explicit "start again" | Small, inside the core |
| **Ordered delivery** | **There** | Nothing | None |
| **Several requests at once** | **There**, by id: up to 8 a link, 2 of them reads | Large answers block small ones | Small: keep answers small |
| **A chat opens from memory** | **Missing** | A store in the page | Small, no protocol change |
| **The app opens from disk** | **Missing on purpose**: the phone keeps no words | A ruling, then an encrypted store | Medium, and a privacy cost |
| **Send shown at once** | **Missing** | A bubble for a message on its way | Small, no protocol change |
| **Safe to retry** | **There.** The id is on disk before the act, and a second one is not acted on | An early word that the home has it; the message's entry naming its action | Small, goes with the follow frame |
| **Top chats read ahead** | **By accident**: the Inbox reads a whole page for one line, then drops it | Keep it | Small |
| **Warm across app switches** | **There** since #10363: the link is kept for up to 25 s behind | Nothing | None |
| **Binary framing** | **Partly**: sealed binary frames with JSON inside | Nothing worth doing now | See below |
| **A reply as it is written** | **Missing**: hooks give only the finished message | Needs chats at level 3 (ADR 0073, ADR 0138) | Large, not the phone's work |

### The design

- **The home pushes and the phone keeps up.** A phone follows a chat with the last sequence it holds.
  The home answers with the entries that moved, whole, each put in place by its id, then sends each
  change as it happens. If it no longer holds that sequence it says "start again". Reading by page
  stays for going back.
- **The page draws what it holds, then puts it right.** Every screen draws first from memory.
- **Nothing the person does waits for the network to be seen.** The bubble shows the state of the
  message: sending, sent, taken by the chat, or refused.
- **The home holds the truth, and masks before anything leaves.** Nothing here changes that. The
  phone's copy is a cache that the home can empty.

**Until level 3, a phone can show a reply soon after it is finished, never as it is written.** The
terminal screen, which is pushed at most twice a second, is the only live view until then.

### Not worth doing now

- **A binary encoding in place of JSON.** A snapshot of 200 chats (105 KB) took 0.06 ms to write and
  0.13 ms to read. Drawing it costs far more. What hurts is doing all of it once for each change.
- **Compression.** It would save little on a home network. Compressing private text before sealing
  it also lets its length say something about its content. If a relay ever makes bytes matter, that
  needs a security review of its own.
- **QUIC.** It would stop one answer from blocking another, but it changes the route ADR 0136 chose.
  Small answers get most of the gain.

## 3. Budgets

These are targets. None has been measured on a phone. "Near" is a link with a 5 ms round trip and "far"
one with 80 ms.

| | What the person feels | Target, p95 | Today, from the code |
|---|---|---|---|
| P1 | App start to the first live text | ≤ 1.5 s near, ≤ 2 s far | About 0.9 s to the page on a simulator (`ios/TRIAL.md`), then the connection |
| P2 | Back to the app: last text shown | ≤ 100 ms | Kept while iOS keeps the app |
| P3 | Back to the app: live again | ≤ 300 ms near, ≤ 1 s far | 7 round trips |
| P4 | Open a chat seen since the app started | ≤ 100 ms (the window's L2) | A read |
| P5 | Open any other chat | ≤ 300 ms near, ≤ 500 ms far | A read, and its masks |
| P6 | Reply finished to reply drawn | ≤ 500 ms near, ≤ 700 ms far | 1.5 s on average, 4.5 s at worst, plus reads |
| P7 | Unlock to the message drawn | ≤ 100 ms | After the chat takes it, then a read |
| P8 | Unlock to "the home has it" | ≤ 300 ms near, ≤ 500 ms far | Not said on its own; `done` can take 15 s |
| P9 | Masks for one read of a page | ≤ 20 ms, and 0 when nothing moved | 1 to 260 ms, every time |
| P10 | Reads in a minute with a chat open | 0 | About 12 polls while it runs, more with open entries |

**Without a device, in CI.** The host's phone tests already have a phone's end that speaks the real
protocol to a real host in one process. Put a delay on that link, and count round trips, bytes and
reads: counts don't depend on the runner, so they can be hard limits. Record times as evidence until
they are steady, as ADR 0086 has it. The page's half (P4, P7) runs in the browser tests over a
stand-in home that answers late, or never.

**On the device.** A panel in debug and TestFlight builds with the last times of each row. It holds
times and counts, never words. The phone's and the computer's clocks are never compared: the home
says how long ago it heard something, and the phone adds half a round trip.

## 4. What the masks cost

Measured with a throwaway program that calls `masked_for_a_phone` in a release build, on an M4 Pro
with other work running (load about 9). The values were made up. Figures are **median (best)** in
milliseconds. Read them for their shape: the machine was busy, and the spread is wide.

| Text | No values | 5 values, 5 lengths | 20 values, 12 lengths | 60 values, 24 lengths |
|---|---|---|---|---|
| 50 short entries (8 KB) | 0.2 (0.2) | 4 (2) | 11 (5) | 20 (9) |
| A full page, 50 entries (65 KB) | 1.2 (1.1) | 51 (32) | 161 (68) | 261 (188) |
| A full page, 8 long entries (66 KB) | 1.2 (1.1) | 42 (24) | 104 (59) | 335 (290) |
| One changed file, 20 KB a side | 1.4 (1.1) | 24 (14) | 76 (39) | 228 (186) |
| One changed file, 200 KB a side | 20 (12) | 341 (329) | 824 (758) | 2,229 (2,057) |

- **The cost is the search for remembered values**, not the patterns. `seen::found_in` takes an
  HMAC-SHA256 of every run of bytes in the text, once for each distinct length remembered. The cost
  is the text's bytes times the number of lengths, and both grow over a day's work.
- **It holds one lock for the whole process** while it does, so a large diff holds up everything else
  that asks what is remembered.
- **A big diff can't be masked in time.** A read of changes has 10 s for up to 200 files. At the
  figures above, five files of 200 KB with 60 values are already past it.
- **Memory is small.** The 200 KB file took 3.6 MB above the start at its peak, and a page took less
  than 25 KB. Text with percent signs or HTML entities costs more, about 10 bytes for each decoded
  byte, up to 2 MiB of decoded text (read from the code, not measured).

### What to keep

**Masked text is final only until the home learns another value.** An entry isn't "final once marked":
a password read from the vault a minute later may stand in an old entry. `seen::generation()` counts
those moments, so the rule is:

| Keep | Good while | Never keep |
|---|---|---|
| Each entry's masked text, in the turn record | The generation it was masked under is still the current one | The text from before the mask |
| Each changed file's masked hunks, bounded by bytes | The same, and both sides of the file are the same | Anything on disk |

When the generation moves, mask again and send again. An entry that was cut is then withheld, as now.

**Benchmark.** The repository has none for the masks. Add one with criterion over the table's rows,
run in a process of its own because what is remembered is global, and recorded on `main` as evidence
before it gates anything.

## 5. The plan

### Tickets

In order. Each ships by itself unless it names another. "Protocol" says whether it needs a number.

| | Ticket | Protocol | Needs | Moves |
|---|---|---|---|---|
| 1 | #10349 Keep an entry's masked text until a new value is learned | no | | P5, P6, P9 |
| 2 | #10350 Open a chat from the page's memory | no | | P4 |
| 3 | #10351 Rule on the follow frame for a conversation | **decides it** | a ruling | P6, P8, P10 |
| 4 | #10352 Show a sent message at once | no | | P7 |
| 5 | #10353 Send a state change when it happens, not on a timer | no | | P6 |
| 6 | #10354 Search for remembered values without holding the lock | no | | P9 |
| 7 | #10355 Benchmark the masks | no | | P9 |
| 8 | #10356 Measure the phone against a home in CI | no | | all |
| 9 | #10357 Count every change to a conversation | no | | P6 |
| 10 | #10358 Home sends a followed conversation | **new minor** | #10351, #10357 | P6, P10 |
| 11 | #10359 Phone draws a followed conversation | **new minor** | #10358 | P6, P10 |
| 12 | #10360 Make the search for remembered values cheap | no | #10355 | P5, P9 |
| 13 | #10361 Keep a chat's masked changes | no | | diffs |
| 14 | #10362 One snapshot for each burst, off the main thread | no | | P1, P3 |
| 15 | #10363 Keep the link through a short switch away | no | | P3 |
| 16 | #10364 Show times on the device | no | | all |
| 17 | #10365 Fewer round trips to connect | link behaviour, no number | | P1, P3 far |
| 18 | #10366 Rule on keeping the last view on the phone | maybe | a ruling | P1 |

#10353 alone takes the wait for a reply from 4.5 s at worst to under 2 s. #10357, #10358 and #10359
remove the rest. #10365 matters little until there is a relay, and should land before one.

### Protocol numbers

- **1.7 is spoken for twice.** #10341 takes it for starting a chat, and ADR 0139 pencils it in for
  typing. The follow frame takes the next free minor when it is built, and ADR 0139 is put right.
- A minor only adds. A home before it ends the link on a frame it does not know, so a phone sends one
  only where the minor agreed has it, and keeps the old way for older homes.

### What a wrong choice now makes hard later

- **Polling as the public way to follow.** Each client built on "read again after this id" must be
  served for as long as the major lives, and at least 12 months after the next one. Decide the push
  before a second client exists.
- **"After this id" as the cursor.** It can't say that an old entry changed. A sequence can.
- **`EntryKind::Sent.act` as a number.** An action's id is a ULID, and the field is a `u64` that no home
  fills in. Filling it with something else would fix the wrong type for good. Add a new field.
- **Text patches in the first follow frame.** They need rules for order and loss, and masks can't be
  applied to a part of a word. Whole entries come first, and level 3 can add pieces later.
- **Two read slots as the only limit.** Reading ahead can take both and leave the chat the person
  opens refused. Give the open chat a way that isn't a slot before adding more reads.
- **A cache on the phone with no way to empty it.** Once words are on disk there, a value learned later
  can't be taken back unless the home can say so. Decide that signal before the first byte is kept.
- **Caching text from before the mask**, anywhere, to save time. It breaks the rule everything else
  here rests on.

## 6. Not known

- **No figure here is from a real iPhone**, over Wi-Fi or asleep and woken.
- How many values, of how many lengths, a person's window really remembers by the end of a day.
- How long a chat takes to take a message once purlis's line is typed.
- How often iOS ends the app in the background, which decides whether #10366 is worth its cost.
- Whether the home takes bytes sent early at each step of the connection (#10365).
