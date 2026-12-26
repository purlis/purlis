# How a phone follows a conversation

The frames that replace reading a chat's conversation again and again (#10351), built in client
protocol 1.8 and session protocol 1.127. The rules are in
[ADR 0135's amendment of 2026-12-24](adr/0135/2026-12-24-a-conversation-is-followed.md). The code is
in `purlis-core`'s `dispatched/turns.rs` (the record), the app's `phonefollows.rs` (take, mask, send),
`purlis-host`'s `hosting/of_phone_follows.rs` and `phones/serving.rs` (the relay), `ios/bridge` and
`app/src/phone/talk.ts` (the phone).

## In short

- A phone **follows one chat**. The home answers with the newest page, then sends each entry that is
  new or changed, whole, as it happens.
- The phone holds a **cursor**: an epoch and a count. It sends the cursor to go on after a gap.
- The home has two answers: **moved** (put these entries in place) or **start** (throw away what you
  hold, here is the newest page). Whenever *moved* could be wrong, the home says *start*.
- **One batch at a time.** The next is made only when the link has taken the last, from the
  conversation as it is then. Nothing queues.
- When the home **learns a value to mask**, the epoch changes, so every cursor before it gets *start*.
- Following is **not a read**, so it takes neither of a phone's two read slots.

## The path

```text
turn record -> window: take, mask, send -> session host: one place per link -> phone's link -> page
     ^                                          |
     +--- the next batch, once this is taken ---+
```

The window holds the words and does the masking, as it does for a read. The host holds at most one
masked batch for each link, in memory.

## 1. Frames between phone and home

```rust
// FromClient, new
FollowChat   { id: u64, chat: String, run: String, since: Option<ChatCursor> }
UnfollowChat { id: u64 }

// FromHome, new
Conversation { id: u64, at_ms: u64, shown: Box<Followed> }
Taken        { id: u64 }

struct ChatCursor { epoch: String, count: u64 }

enum Followed {
    Start { cursor: ChatCursor, entries: Vec<EntryShown>, earlier: Option<u64>, from_start: bool },
    Moved { cursor: ChatCursor, entries: Vec<EntryShown> },
    OpenOnYourComputer {},     // with the reason #10347 adds, in the same shape
    Refused { why: String },
    Gone {},
}

// Moved, the snapshot's changes, new
ForgetConversations {}

// Fields added to frames there are, each optional
ReadShown::Conversation.cursor: Option<ChatCursor>
EntryShown.at_ms:               Option<u64>
EntryKind::Sent.action:         Option<String>
```

`EntryShown`, `earlier` and `from_start` mean what they mean in a read (1.5). An optional field that
is none is left out. An entry of a kind the phone does not know is left out as it is read.

| `shown` | What the phone does with the words it holds | The follow |
|---|---|---|
| `start` | Drops all of them and holds these | goes on |
| `moved` | Puts each entry in place by its `id`, whole. No entries means nothing moved | goes on |
| `open_on_your_computer` | Drops all of them, and says where to read | goes on: a `start` may come |
| `refused` | Keeps them, marked as not live, and [reads by page](#7-older-phones-homes-and-windows) | over |
| `gone` | Keeps them, and says the chat has ended | over |

After `forget_conversations`, `refused`, `gone` and a lost link drop them where no `start` made since
came
([section 3](#3-when-the-home-learns-a-value)).

- **A follow is always answered**, if only by a `moved` with no entries. That first answer is when the
  phone stops saying that what it shows is not live.
- **`id` is the phone's**, never used twice on a link. The phone passes over a frame for another `id`,
  and the home passes over an `unfollow_chat` for one.
- **`taken`** says that the action sent as `id` is on the home's disk and will not be done twice.
  `acted` still says what it came to. An action refused before it is written gets `acted` alone.
- **`action`** is the id of the action that sent a message (a ULID), so the phone knows its own
  message without comparing words. `act`, a number no home has ever sent, is retired: its name is not
  used again.
- **`at_ms`** is the home's time in milliseconds. A frame's less its entry's is how long the home took,
  with no use of the phone's clock.

## 2. The cursor

Each conversation the window holds has:

- a **count**, which goes up by one with every entry added and every entry changed in place. Each
  entry keeps the count of its last change;
- an **epoch**, a random id. **A new epoch is made whenever a cursor could no longer be trusted:**

| A new epoch | Because |
|---|---|
| The conversation is new: another run, or the window started again | It is not the one the cursor counts |
| The window learned a value to mask | Everything sent before was masked without it |
| An entry was taken back, as a message that never reached the chat is | A list of changes cannot say that something is gone |

The window answers a cursor with `moved` only where all of these hold, and otherwise with `start`:

1. the epoch is the conversation's own, and the count is not past its count;
2. no entry whose last change is after the cursor was dropped at the record's bounds (200 entries,
   256 KiB);
3. everything that moved after the cursor fits in one page (50 entries, 64 KiB of text).

So one batch is always the whole of what moved, and its cursor covers it. A phone never holds part of
an answer, and no gap is silent.

A host that restarts loses no one's place, because the epoch is the window's. A second window on the
same project has a conversation and an epoch of its own, so moving to it gives `start`.

## 3. When the home learns a value

**What was sent cannot be called back. It is replaced.** An entry is masked with the values known at
that moment, and a value learned later may stand in it.

**What the window does for every batch:**

1. Under the project's ledger, make a new epoch if a value was learned since the last one, and take
   what to send.
2. Let go of the ledger and mask.
3. If a value was learned meanwhile, throw the batch away and go back to 1. After five times, send
   `open_on_your_computer`, and try again when the next value is learned or the next entry moves.
4. Check that the chat may still be read, and send.

**When a value is learned while a phone follows**, the window is woken at once and does the same. It
does not wait for the batch before to be taken.

| What | What happens to it |
|---|---|
| The newest page | Sent again whole in `start`, masked with the new value too |
| Older pages the phone had read | Dropped by the phone at `start`, and read again if they are on show |
| An entry the home no longer holds | Dropped by the phone at `start`. It cannot be sent again |
| An entry that had been cut to 8 KiB | Sent as withheld, as a read does today: what was cut off cannot be masked again |
| A batch the link has not begun to write | Replaced by the `start` as that reaches the host |
| A batch the link has begun to write | Goes out whole, with the `start` behind it |
| A page read under the old epoch, still on its way | Dropped by the phone, by its `cursor`, and asked for again |
| A page the phone asked for before `forget_conversations`, whichever way it reads | Dropped by the phone, and asked for again |
| A conversation the phone keeps in memory and does not follow | Dropped at `forget_conversations` |

**`forget_conversations`** is an ordinary change of the snapshot's stream, with a revision, so a phone
that comes back from its cursor is sent it. It drops every conversation held but the one followed, whose
words stand until the `start` that takes their place. A new snapshot does the same.

**The `start` that takes their place is one made after the value was learned.** Neither the order the
frames come in nor a frame's time says that, so:

- the phone follows the chat again, with no cursor, as it hears `forget_conversations`: what the new
  follow sends was asked for since. It does so at most once in 2 seconds, however many values are
  learned. A `start` of a follow from before is drawn, and the words still count as those to drop;
- the host lets go of every batch a link has not taken, before the phones are told. Until the phone
  follows again, it sends the old follow no `moved`, as what that goes on from may be missing.

Where the follow is over (`gone`, `refused`), or the link is lost, before that `start` or
`open_on_your_computer` came, the words are dropped then. They do not stand for the ten minutes.

**After ten minutes without a link the phone lets go of what it holds of
conversations**, as ruled that day. The phone keeps conversations in the page's memory only (#10350): none is
written on the phone, as ruled on 2026-12-24, and #10366 waits.

**The place on the screen is kept.** Where the person has scrolled back, the page notes the `id` at the
top of the view, and after `start` reads back by page until it has that entry or there are no more.

## 4. Order

One link carries everything in the order it was written. Beyond that:

- **The conversation and the snapshot are two streams, and neither waits for the other.** A chat may
  be *Idle* in one a moment before its reply is in the other. The chat's state, its run and the turn a
  message names come only from the snapshot, never from an entry.
- **A new run is a new follow.** The old one is `gone`. The phone follows the run the snapshot names.
- **`acted` and the message's own entry come in either order.** The phone drops its own bubble when it
  holds the entry with that `action`, or when `acted` says nothing was done.
- **An earlier page and a batch may cross.** The page says the `cursor` it was taken at. In the same
  epoch, the phone keeps for each entry the copy with the higher count, taking the frame's count as
  the count of all in it. It keeps a changed entry older than any it draws until that page comes.
- **A chat's last words come before `gone`.** The host puts `gone` behind a batch not yet taken, not in
  its place. Once the run ends, the window has one second to send what the chat said last.
- **An older entry may come in a `moved` after a `start`**, where one changes that the newest page did
  not reach. The phone keeps it aside until that page is read.

## 5. Flow and limits

**One batch at a time.** The window sends a batch as a command, and the host answers it only when the
phone's link has taken the batch to write. Until then the window makes no other, and entries go on
changing in the record. The next batch holds each entry once, as it is then. So:

- the first change after a quiet moment leaves at once, with no timer;
- a burst gathers behind the batch on its way;
- a slow phone gets fewer, newer batches, and `start` where more than a page moved;
- a phone that takes nothing costs one batch, until the link's write limit (20 seconds) ends it.

Only `start`, `open_on_your_computer` and `refused` may be sent over a batch not yet taken, and each
takes its place. The host refuses a second `moved`, as it would lose the first.

| Limit | Value |
|---|---|
| Follows on a link | 1. A second replaces the first. A phone has at most 4 links |
| Follows a phone may begin | 60 in a minute over all its links, then `refused` |
| One batch | 50 entries and 64 KiB of text, as a page |
| Batches held by the host for a link | 1, and the one being written |
| Batches the app holds for a page that takes none | 32, then it follows afresh once the page asks |
| Read slots taken | 0. The two stay for earlier pages, reports, changes and history |
| Actions at work taken | 0 of 8 |

**What goes first on the link:** its end, the phone's own frames, outcomes, asks and other changes of
the snapshot, then the conversation, then the screen. The link looks again after each batch, so an ask
waits behind one batch at most.

**A quiet window is still there.** With nothing sent for 5 seconds the window says so to the host,
which sends the phone nothing. It says so too each time it makes a batch again. A window silent for 15 seconds is taken as gone, and the phone is told
`refused`. That clock stands still while the host holds a batch, as then the window waits on the host.
These are the screen's numbers (ADR 0139).

## 6. After a lost link

The home keeps nothing for a link. The phone sends `follow` and `follow_chat` together, each with its
cursor, without waiting for an answer in between.

| The phone was away, and | The answer |
|---|---|
| nothing moved | `moved` with no entries |
| up to a page moved | `moved` with those entries, each as it is now |
| more moved, or any case of a new epoch | `start` |
| the run ended | `gone` |
| no window holds the project | `refused` |

A phone unfollows when the person leaves the conversation. Its link closes when the app has been away
from the front for 25 seconds, or sooner where iOS ends its time or locks the phone (#10363). Until
then it takes batches as they come and sends nothing of its own. It may follow a chat it had left from the cursor it kept.

## 7. Older phones, homes and windows

| Phone | Home | What happens |
|---|---|---|
| before 1.8 | any | Reads by page as now. The home sends it none of the new frames or fields |
| 1.8 | before 1.8 | The phone never sends `follow_chat`, which would end the link. It reads by page, on today's timers |
| 1.8 | 1.8, its window before 1.127 | `refused`, and the phone reads by page |

The timers in `app/src/phone/talk.ts` stay for those cases alone. After `refused`, the phone tries to
follow again on the next link, when the chat is opened again, or when the person asks.

**The read by page stays for as long as client protocol 1 does**, because paging back is that read.

## 8. Beside the screen

The terminal screen is already pushed (1.6). Its frames do not change. The two become one mechanism
inside the home.

| | Screen | Conversation |
|---|---|---|
| What it is | A picture: only the newest matters | A list: every entry matters |
| A frame | The whole screen | Whole entries, or a new start |
| Going on after a gap | Never: the next one is whole | By the cursor |
| Pace | At most two a second | As the link takes them |
| A value learned | A new screen at once, and `learned` drops the history read | `start`, which drops the older pages |

Both are begun and ended by the phone's `id`, one at a time on a link, and end with it. Both have one
place in the host for what the link has not taken, the 5 and 15 second rule, and a check before each
that the phone is paired and the chat may be read.

The host's place for a screen (`Newest`) and its watch (`Watching`) become one type used by both, and
so does the window's loop that waits, masks and sends. A phone may have one of each at once.

## 9. Frames between host and window

Session protocol 1.127, sent only to a window that has it:

```rust
Pushed::FollowForAPhone   { follow: u64, project, chat: u32, program, run, by, since }
Pushed::UnfollowForAPhone { follow: u64 }

Command::PhoneConversation { follow: u64, shown: PhoneConversation }
    // Start | Moved | Unchanged | OpenOnYourComputer | Refused | Gone
    // Answered Done once the phone's link has taken it, or it was replaced.
    // Unchanged is answered at once. Refused as NOT_WATCHED where nobody follows.
Command::ForgetPhoneConversations {}   // this window learned a value

MessageToDeliver.action: Option<String>
```

- `PhoneConversation` is in no lane, as `PhoneScreen` is, so an answer held back holds up nothing
  else. The log of late answers (#6437) leaves it out.
- The host checks what a window sends: at most 50 entries, 64 KiB of text, and a frame that fits. Past
  that the follow ends as `refused`.
- The host checks that the phone is still paired as each batch is taken.
- The event log says that a phone began to follow a chat, and when (`phone.followed`), as it does for a
  screen. It holds nothing of what was sent. A read by page is not recorded today, and stays so.

## 10. An example

Each frame is its length in four bytes, highest first, then JSON. This is what goes inside the sealed
link. The ids are made up.

The phone opens a chat:

```text
phone 00 00 00 60  (96 bytes)
{"follow_chat":{"id":21,"chat":"01J9ZQ3V7K8M2N4P6R8T0V2X5A","run":"01J9ZQ3V7K8M2N4P6R8T0V2X5B"}}
```

The home answers with the newest page:

```text
home  00 00 01 dc  (476 bytes)
{"conversation":{"id":21,"at_ms":1797500000040,"shown":{"start":{"cursor":{"epoch":"01J9ZQ4A000000000000000001","count":3},"entries":[{"id":1,"at":1797499991,"turn":1,"kind":{"asked":{"text":"Fix the flaky test."}},"at_ms":1797499991000},{"id":2,"at":1797499995,"turn":1,"kind":{"ran":{"line":"cargo test","failed":false}},"at_ms":1797499995000},{"id":3,"at":1797499999,"turn":1,"kind":{"answered":{"text":"The test passes now."}},"at_ms":1797499999000}],"from_start":true}}}}
```

The phone sends a message as action 22 (`act`, as today). The home has it on disk:

```text
home  00 00 00 13  (19 bytes)
{"taken":{"id":22}}
```

The message is in the conversation, waiting. `acted` for 22 comes in its own time:

```text
home  00 00 01 29  (297 bytes)
{"conversation":{"id":21,"at_ms":1797500005010,"shown":{"moved":{"cursor":{"epoch":"01J9ZQ4A000000000000000001","count":4},"entries":[{"id":4,"at":1797500005,"turn":1,"kind":{"sent":{"text":"Go on.","by":"phone","state":"waiting","action":"01J9ZQ5C000000000000000003"}},"at_ms":1797500005000}]}}}}
```

The chat takes the message and runs a command. Both changes are in one batch:

```text
home  00 00 01 95  (405 bytes)
{"conversation":{"id":21,"at_ms":1797500006010,"shown":{"moved":{"cursor":{"epoch":"01J9ZQ4A000000000000000001","count":6},"entries":[{"id":4,"at":1797500005,"turn":1,"kind":{"sent":{"text":"Go on.","by":"phone","state":"delivered","action":"01J9ZQ5C000000000000000003"}},"at_ms":1797500005000},{"id":5,"at":1797500006,"turn":2,"kind":{"ran":{"line":"git diff","failed":false}},"at_ms":1797500006000}]}}}}
```

The link drops. On the next one the phone goes on from its cursor:

```text
phone 00 00 00 99  (153 bytes)
{"follow_chat":{"id":23,"chat":"01J9ZQ3V7K8M2N4P6R8T0V2X5A","run":"01J9ZQ3V7K8M2N4P6R8T0V2X5B","since":{"epoch":"01J9ZQ4A000000000000000001","count":6}}}
```

Nothing had moved:

```text
home  00 00 00 8b  (139 bytes)
{"conversation":{"id":23,"at_ms":1797500020000,"shown":{"moved":{"cursor":{"epoch":"01J9ZQ4A000000000000000001","count":6},"entries":[]}}}}
```

The home learns a value, so the epoch is another. It sends the newest page again, whole:

```text
home  00 00 02 e7  (743 bytes)
{"conversation":{"id":23,"at_ms":1797500030120,"shown":{"start":{"cursor":{"epoch":"01J9ZQ4B000000000000000002","count":6},"entries":[{"id":1,"at":1797499991,"turn":1,"kind":{"asked":{"text":"Fix the flaky test."}},"at_ms":1797499991000},{"id":2,"at":1797499995,"turn":1,"kind":{"ran":{"line":"cargo test","failed":false}},"at_ms":1797499995000},{"id":3,"at":1797499999,"turn":1,"kind":{"answered":{"text":"The test passes now."}},"at_ms":1797499999000},{"id":4,"at":1797500005,"turn":1,"kind":{"sent":{"text":"Go on.","by":"phone","state":"delivered","action":"01J9ZQ5C000000000000000003"}},"at_ms":1797500005000},{"id":5,"at":1797500006,"turn":2,"kind":{"ran":{"line":"git diff","failed":false}},"at_ms":1797500006000}],"from_start":true}}}}
```

The person leaves the chat:

```text
phone 00 00 00 1b  (27 bytes)
{"unfollow_chat":{"id":23}}
```

## 11. Tests

**The harness is the host's own phone tests** (`crates/host/src/phones/tests.rs`): a phone's end that
speaks the client protocol to a real host in one process, with the test as the window. #10356 adds a
link with a delay. For this, the window's end also gets a real turn record and real masks. Each test is
seen to fail first. Counts are limits in CI. Times are evidence until they are steady (ADR 0086).

**The record** (`purlis-core`, with #10357)

- `every_path_that_changes_an_entry_moves_the_count`
- `what_moved_after_a_cursor_put_over_what_was_held_there_gives_the_same_conversation`: a property test
  over random entries, changes, drops at the bounds, entries taken back, values learned and lost links
- `a_cursor_older_than_a_dropped_change_starts_again`
- `an_entry_taken_back_starts_again`
- `more_than_a_page_of_changes_starts_again`

**The window**

- `a_value_learned_while_a_batch_is_masked_is_masked_in_what_is_sent`
- `a_value_learned_while_followed_sends_the_newest_page_again_at_once`, with a batch still untaken
- `a_cut_entry_is_withheld_after_a_value_is_learned`
- `nothing_is_masked_while_the_ledger_is_held`
- `a_chat_that_may_no_longer_be_read_is_sent_no_more`

**The host, end to end**

- `a_follow_with_nothing_moved_is_answered_empty`
- `a_link_that_comes_back_is_sent_what_moved_and_nothing_else`
- `a_phone_that_reads_nothing_holds_one_batch`: 10,000 entries, and the batches held stay at one
- `a_start_takes_the_place_of_a_batch_not_yet_taken`, `a_second_moved_is_refused`
- `a_start_not_taken_yet_is_never_sent_after_word_to_let_go_of_conversations`
- `the_last_reply_comes_before_gone`
- `an_ask_goes_before_a_waiting_batch`
- `two_reads_are_answered_while_a_chat_is_followed`
- `a_phone_removed_while_following_is_sent_nothing_more`
- `a_silent_window_ends_the_follow_and_one_waiting_on_the_phone_does_not`
- `a_phone_that_comes_back_is_told_to_forget_conversations`
- `taken_is_sent_only_once_the_action_is_on_disk`

**Versions**

- Every frame above is added to `crates/client-protocol/tests/fixtures/client-protocol.jsonl` and
  replayed.
- `a_client_before_1_8_is_sent_nothing_of_a_follow`, and the same for a window before 1.127
- `no_frame_and_no_action_a_client_can_send_types_into_a_terminal` names the two new frames.

**The phone** (bridge and page, over a stand-in home)

- A page and a batch that cross, in both orders, give the same conversation.
- A page of another epoch is dropped and asked for again, and so is one asked for before
  `forget_conversations`.
- A `start` made before `forget_conversations` never passes for the one that takes the words' place.
- A `start` while scrolled back keeps the entry at the top of the view.
- With a home of 1.8, an open chat makes **no read** but for earlier pages. With an older one, today's
  conversation tests pass unchanged.

**Counted in CI**, at 5 ms and 80 ms of delay:

| | Limit |
|---|---|
| Round trips from `follow_chat` to the first words | 1 |
| Round trips to go on after a lost link, once linked | 1, for the snapshot and the chat together |
| Timers between the turn record and the frame | 0: the test's clock stands still |
| Reads in a minute with a chat open | 0 |
| Masks called for an entry that has not changed | 0 (with #10349) |

## 12. Weighed, and left out

| | Why not |
|---|---|
| Changes as patches of text | They need rules for order and loss, and part of a word cannot be masked. Level 3 may add pieces later |
| A list of entries that are gone | The record would have to remember what it dropped. It is rare, and `start` says it |
| After a value is learned, sending only the entries whose words changed | The phone would need more rules to know which older entries still stand. One page costs little |
| Several batches for a long gap | The person wants the newest first, and `start` gives it |
| The host merging batches for a slow phone | The record already does it: one entry, as it is now |
| Following several chats | The snapshot already says which chats moved. `id` leaves room for it |
| Using `learned`, the screen's count | It counts from the start of one watch, so it says nothing on the next link |
