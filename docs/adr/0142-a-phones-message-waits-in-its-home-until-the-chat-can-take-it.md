# A phone's message waits in its home until the chat can take it

Status: **accepted** (2026-12-27) by the operator, with the screens in
[`docs/phone-app-design.md`](../phone-app-design.md), *A message that waits*. The three questions it
left open are answered in *Settled by the operator*. It is not built yet.

It changes [ADR 0135](0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) §4 and leans on
[ADR 0136](0136-a-phone-is-paired-once-by-a-code-and-reaches-its-home-only-by-its-own-key.md) §6 and
§8 and
[ADR 0139](0139-a-conversation-is-one-channel-any-client-draws-and-a-phone-sees-a-chats-terminal-as-masked-text.md).

**It is built after two other changes:**

- **When a phone's line may be typed** (#10600), *the gate* below. Delivery calls it.
- **The key a phone signs with**, the *approval key* of ADR 0136 as amended
  (`docs/adr/0136/2026-12-26-approvals-use-face-id-only.md`, #10724): Face ID or Touch ID, and never
  the passcode. The build starts once that key's step in the client protocol is on `main`, since a
  waiting message is signed with that key.

## The problem

A message sent from a phone to a chat at work is refused: *this chat is at work, so nothing was sent.
Send it once the chat waits for you.* The rule behind it is right, because purlis types only at a
prompt known to be empty, in a chat at rest. But it leaves the person to watch the chat and press
Send at the right moment, which is what a phone is meant to spare them.

ADR 0135 §4 already has a message that is *waiting to be delivered*. Nothing holds one for longer than
15 seconds today.

## The decision

**A message sent while its chat is at work waits in the home. The home hands it to the chat by the
same gate as any phone's message, the first time that gate opens, and the phone shows it as waiting,
sent, not sent or cancelled. Nothing is ever typed during a turn.**

### 1. When a message waits, and when it is refused

The home asks the gate when the message arrives.

| The chat | What happens |
|---|---|
| at rest, its prompt known to be empty | sent at once, as today |
| in a turn, or in one of its own in the background | **it waits** |
| waiting on an ask | refused, as today: *answer it first* |
| at rest, and the gate refuses it for its prompt | refused at once with the gate's words, as in #10600 |
| ended, hibernated or being stopped; on a harness purlis does not type into; with no window that holds its project | refused at once, as today |
| begun a turn since the last one the phone saw | *changed*, as today |

So the only answer that changes is the one for a chat at work.

**A new message is refused while an ask is open** because the person may mean it as the answer. Held
back, it would leave the chat waiting on a question they believe they answered.

### 2. When it is sent

- **The gate is asked, never copied.** Delivery calls the function that judges a phone's message now.
  A change to that rule changes this with it, and no part of it is written here.
- **It is asked when something it reads may have moved**: a turn ended, an ask closed, the prompt
  became known to be empty, a window came back.
- **Only a turn's end that the harness reported counts as rest.** No harness reports a turn the person
  interrupted, so after one the message goes on waiting, and never starts the chat again just after
  it was stopped.
- **A chat asked something is not at rest.** An ask that opens after the message was queued keeps it
  waiting. The message never answers the ask, and it goes once the turn is over.
- **A chat about to be handed a message raises no *needs you*** at that turn's end, as before any line
  of purlis's own. Where the gate does not open, it raises it as usual.
- **It holds for the run the phone saw.** A chat started again is another run, and gets nothing from
  the last one's list.
- **Turns that begin after it was queued do not drop it**, whoever began them. A chat that hands out
  work is woken by every report, so its messages would otherwise never arrive.

**A message is *sent* when the chat's own hook has taken its words**, at the turn that begins with them
(ADR 0076), and only then. That purlis typed its line says nothing of the message: until the hook takes
the words the message is *being handed over*. This is what *sent* means everywhere in this record.

**The chat is told that the message is older than its last words.** A turn may end on a question in
plain words that the person has not seen: a waiting *yes, go on* must not read as the answer. The
words purlis puts around a phone's message already say that it approves nothing and answers no
question. For one that waited they add when it was sent, that the chat was at work then, and that the
person had not seen what the chat said since.

### 3. Why not the harness's own queue

The harnesses purlis ships take typing during a turn, and each does something else with it:

| Harness | Enter during a turn, as its documentation has it (December 2026) |
|---|---|
| Claude Code | queued, then given to the turn that is running once its tool calls finish, or sent at its end. Escape sends it at once |
| Codex | put into the turn that is running. Tab queues it for the next |
| opencode | steers the turn that is running. Another key queues it. purlis types nothing into opencode |

So the same press would change work under way in each. No hook says that a line was queued, dropped or
taken back, so purlis could promise neither *sent* nor *cancelled*. The words would also stand in the
terminal as keys. **purlis relies on none of it.**

### 4. Where it waits

**In the home, on disk, held by the session host**, so it outlives the phone locking, the link
dropping, the window closing and the host starting again.

- **At most 5 messages wait for a chat, and 50 in a home.** One more is refused: *5 messages already
  wait for this chat. Cancel one, or send this later.* Or: *50 messages already wait on this computer.
  Cancel one, or send this later.*
- **At most 4 hours from its signed time** (§5), by the home's clock, also over a sleep. A longer wait
  would act on a chat the person no longer has in mind.
- **It is written before the phone is told that it waits**, and marked as being handed over before the
  window is given it. A host that stops while a message is being handed over says *not known* and
  never sends it again.
- **After a restart what waits is kept**, where the chat's run goes on. This replaces ADR 0135 §4's *a
  host restart drops what still waits and says so*. It goes once the gate opens. Until #10601 is
  built, a window opened again over a running chat does not know its prompt, so there the message ends
  as *not sent*, with that reason (§7). Where the run is gone, it is *not sent*.
- **Its words are no longer in the file once it ends**, however it ends: the file is written again
  without them. How it ended is kept for 24 hours, or until the person dismisses it.

**A message goes once at most.** That a hand-over began, and how the message ended, are also written to
the action's kept outcome (ADR 0135 §4), each before the waiting file is written again. The home reads
that outcome before each hand-over: a message that has an end is not handed over, whatever the waiting
file says. The same action sent again gets the outcome it had, and never waits a second time.

| What | Where | Tier |
|---|---|---|
| each waiting message: the signed action with its words and its signature, the phone, the chat and run, when it came, and whether it is being handed over; and how each ended, without its words | `<config>/purlisd/waiting-messages.json` | Machine, device-bound, not rebuildable |

The file is `0600`, and written whole, synced and renamed into place. **The words are plain text in it**,
and its mode and folder are what keep them to this user. No chat's sandbox reads or writes its folder.
It is never saved with a project or synced, and a restore on another machine does not bring it back.
`docs/plane-format.md` has this row, with its tier, since this record was accepted. It says there that
nothing writes the file yet.

**The file is read only where it is a regular file, this user's alone, of a version the home knows and
of at most 16 MiB**, which 50 messages of the longest words a phone may send always fit. A file that
cannot be read sends nothing. The kept outcomes still name each message that has no end: one whose
hand-over had begun ends as *not known*, and any other as *not sent*. Then the file is started again.

**Who sees the words.** They are in the file and in what the chat is handed. No log, event, crash
report or notification has them. The event log says that a message waited, was sent, was not sent and
why, or was cancelled, with the phone and the action's id.

- **The phone that wrote a message** draws its own copy.
- **Any other phone is sent them masked**, by the rules for a chat's line, and only where that chat may
  be read on a phone. The words are masked whole and then cut to 512 bytes, never inside a mask. They
  are masked at each read, by what the masks know then, and never kept masked.
- **Where they can't be masked it says *A message from another phone***, and so it does for a chat that
  may have drawn a value the masks do not know, as after some restarts
  ([ADR 0138 as amended](0138/2026-12-26-what-the-masks-know-outlives-a-restart.md)).

### 5. What the signature covers

**The person signs once, with Face ID or Touch ID, when they press Send. The home sends the message
later under that signature, and only as it says.**

- **Waiting is an action of its own**, *send when the chat waits*, not a field on today's *send*. The
  kind is in the signed bytes (ADR 0136 §6), so a signature for *send now* never lets a message wait.
  A home that does not know the kind refuses it.
- **The home takes this kind only from an approval key.** A phone that has not changed its key yet sends
  a plain *send*, as with an older home, and a chat at work refuses it as today. The snapshot tells the
  phone which key the home holds for it.
- **The signature covers** what it covers for a send: the home, the store, the phone, the action's id,
  the chat, the run, the last turn seen, the words and the home's time last seen, its *signed time*. The
  kind itself means: once, in this run, within 4 hours of that time. Longer would be another kind.
- **The signed time bounds the wait.** A message whose signed time is more than 5 minutes behind the
  home's clock as it arrives is refused as *too old*, as an Allow is. One that waits ends 4 hours after
  its signed time.
- **It is checked twice**: when the message arrives, and again from the file just before it is handed
  over, against the phone's record as it stands then. So a file whose signed part changed sends
  nothing.
- **The key that signed must still be the phone's.** A phone removed or paired again, or a key reported
  gone, ends its waiting messages as *not sent*. This follows the approval key's record, where a
  signature by a key the home no longer holds is refused, one in flight included.
- **Face ID or Touch ID being locked later changes nothing**: the person had already signed.
- **Cancel needs no signature.** It only takes something away, as Deny and Stop do.

### 6. Several messages, and cancel

- **One list for a chat, in the order the home took them**, whichever phone sent them.
- **All that wait go together, in one turn**, each quoted by itself, in order. One at a time, the chat
  could act on the first before it read the second, which is often a correction.
- **Each has its own outcome.** One that may no longer be sent is left out, and the rest go.
- **Cancel takes back one message**, from any paired phone or in the window. It is decided at once, under
  the lock that hands messages over:

  | The message | Cancel answers |
  |---|---|
  | waits | *cancelled*: the chat never gets it |
  | is being handed over | *Too late to cancel: it is being sent.* Nothing is held for later. The state says what became of it, and where it waits again Cancel is offered again |
  | was sent | *Too late to cancel: the chat already has it.* |

- **Any paired phone may cancel any phone's waiting message, with no unlock.** Whoever holds a paired
  phone, unlocked, can do so until the phone is removed on the computer. It can keep a message from
  being sent. It sends nothing, and shows no more of the words than §4 says.
- **The phone that wrote a message is notified when another device cancelled it**, the computer
  included, without its words (§7). It keeps the words, with Use again. Cancel puts words in the box
  only on the phone that wrote them.
- **Cancel needs a link.** With none it is not offered, since the phone could not say that it worked.
  The message still goes.
- **The window lists what waits for a chat**, with Cancel, beside the messages its person sent there.

### 7. When it is not sent

| Why | When |
|---|---|
| the prompt holds words, or a text to send, or is not known; or no window holds the project | the chat has been at rest for **2 minutes** and the gate has not opened |
| the chat ended, was hibernated or was started again | at once |
| **Stop**, from the phone or the computer, or every chat was stopped | at once, before the chat's last turn. Stop's dialog says so first |
| the phone was removed, or its key no longer stands | at once |
| 4 hours passed | then |
| the file of what waits cannot be read (§4) | at once |
| the window handed it over and the chat's hook did not take it, in the time purlis gives any line of its own | the hand-over is ended first, under the same lock, so a late hook gets nothing. The message then waits again, for the next time the gate opens. After the third time it is not sent |

**Two minutes, and not at once**, because the person may be typing at the computer, and a line they
sent holds the prompt back until its turn begins. **And not for hours**, because nobody who is away
from the computer can clear its prompt, and a message that silently waits looks sent.

While the 2 minutes run, the phone already says what holds the message.

**The phone that sent it is notified**, once for each message that was not sent, because its person
put the phone away believing that it will go.

- **It has none of the message's words**, on the lock screen or in the wake-up. It says that a message
  was not sent, and a press opens the chat, where the card has the words and why.
- **It goes the way every notification to a phone goes**: over the link where it is open, and
  otherwise by the content-free wake-up of
  [ADR 0083 as amended](0083/2026-12-17-a-paired-phone-is-woken-by-a-content-free-push.md). It is a
  failure the person *should know* ([ADR 0121](0121-attention-what-waits-on-you-reaches-you-and-nothing-else-interrupts.md),
  item 3), so that phone's quiet and snoozes hold for it.
- **A message another device cancelled** raises one in the same way: it says that a message was
  cancelled.
- **A phone that was removed gets none**, and neither does a message that was sent, or cancelled on the
  phone that wrote it.

### 8. A lost link

- **Before the home has the message**, the phone tries again under the same id for 5 minutes, as now.
  Then it says that it was not sent. A message written with no link is not taken, as now.
- **After the home has it**, the link does not matter. On its next link the phone hears how each
  message stands or ended.
- **The phone keeps the words of a waiting message** until it hears its end and the person has seen it,
  for at most 24 hours, beside the replies it already keeps (`ios/bridge/src/kept.rs`). So a message
  that was not sent can be used again after iOS closed the app.

## What the home tells the phone

**No protocol version is claimed here.** The change that builds this takes the next free minor of the
client and the session protocol at that time, after the one for the phone's key. Each part is an
addition, and a side that does not know it is never sent it.

| Where | What |
|---|---|
| action | *send when the chat waits*: chat, run, last turn, words. Signed. *Done* means that the home has it, as ADR 0135 §4 says |
| action | *take back*: the id of the message's action. No signature. *Done* means cancelled. Too late is a refusal that says which of §6's two it is |
| action | *dismiss*: the id of a message's action that has ended, from the phone that wrote it. No signature. The home lets go of how it ended before the 24 hours are over. The action's kept outcome stays |
| snapshot, and its changes | the messages of each chat: action id, when it came, until when it may wait, whether this phone sent it, its masked words for another phone, and its state |
| a message's state | *waiting*, with what holds it (at work, an ask, the prompt, no window); *being handed over*; *sent*, once the chat's hook took it (§2); *not sent*, with why in the home's words; *cancelled*, and by which device; *not known* |
| session protocol | the host tells the window that a chat has messages, and the window asks for them once its gate opens and answers for each |

- **The conversation gets its entry when the chat gets the message**, not before. So it stands after
  what the chat said meanwhile, where the chat read it.
- **With an older home, or before the phone has its approval key**, the phone sends *send* as today, and
  shows its refusal.

## What it costs

- One more store, which holds a person's words on disk, as plain text, for up to 4 hours.
- A paired phone can cancel what another one sent. The phone that wrote it is told.
- A chat may start working again with nobody there, on words up to 4 hours old. The limits above, and
  what the chat is told of their age, are what bound that.
- A window opened again over running chats does not know their prompts, so what waited for them ends as
  *not sent* until #10601 is built.
- A home with no window sends nothing that waited. That is #10601's question too.

## Alternatives

| Weighed | Why not |
|---|---|
| Keep it on the phone, and send it when the chat rests | iOS stops the app soon after the phone locks, and each send would need Face ID or Touch ID at that moment |
| Keep it in the host's memory | Simpler, and nothing is on disk. But an update of purlis would drop it while the phone shows it as waiting |
| Type it during the turn | See §3 |
| Interrupt the turn to deliver it | It throws work away. Stop is there for the person who wants that |
| A *when it waits* choice beside Send | One more question on each message. The words under the box and Cancel say enough |
| Drop it if any turn begins first | Chats that wait on tasks would never get one |
| One message for each turn | See §6 |

## Settled by the operator

On 2026-12-27, each as recommended:

1. **A message that is not sent raises a notification**, without its words (§7).
2. **The limits** are 4 hours, 2 minutes at rest with a prompt that can't be used, and 5 messages for a
   chat.
3. **The words are on disk while a message waits**, in the Machine tier, and no longer once it ends,
   however it ends (§4). So what waits is kept over a restart of purlis. Until #10601 is built it ends
   as *not sent*, with its reason, where the window no longer knows the chat's prompt.

## Tests

Each is seen to fail first.

| Where | Test |
|---|---|
| the home | `a_message_to_a_chat_at_work_waits_and_goes_as_its_turn_ends`, `nothing_is_typed_during_a_turn`, `delivery_asks_the_same_gate_as_a_message_sent_now`, `an_interrupted_turn_sends_nothing`, `a_waiting_message_never_answers_an_ask`, `a_new_message_is_refused_while_an_ask_is_open`, `messages_go_together_in_the_order_they_came`, `a_later_turn_does_not_drop_what_waits`, `another_run_gets_nothing_of_the_last_ones`, `a_message_is_sent_only_once_the_chats_hook_took_it`, `another_phone_is_sent_a_waiting_message_masked_or_not_at_all` |
| its end | `two_minutes_at_rest_with_words_in_the_prompt_ends_it_with_the_gates_words`, `four_hours_end_it_also_over_a_sleep`, `a_stop_drops_what_waits_before_the_last_turn`, `a_message_is_cancelled_or_handed_over_and_never_both`, `a_cancel_during_a_hand_over_says_it_is_being_sent`, `another_phones_cancel_ends_it_and_notifies_the_phone_that_wrote_it`, `the_sixth_message_for_a_chat_is_refused`, `the_fifty_first_message_in_a_home_is_refused`, `the_third_hand_over_not_taken_ends_it`, `a_hook_after_its_hand_over_ended_gets_nothing`, `a_message_not_sent_notifies_the_phone_that_sent_it_without_its_words`, `a_dismissed_end_is_let_go_of_and_its_outcome_stays` |
| the signature | `a_signature_for_send_never_lets_a_message_wait`, `a_message_signed_by_a_key_from_before_the_change_does_not_wait`, `a_message_signed_more_than_five_minutes_ago_is_too_old`, `the_wait_ends_four_hours_after_the_signed_time`, `a_message_whose_signed_part_changed_on_disk_is_not_sent`, `a_removed_phones_message_is_not_sent`, `a_message_signed_by_a_key_reported_gone_is_not_sent`, `a_cancel_needs_no_signature` |
| the store | `what_waits_is_on_disk_before_the_phone_is_told`, `a_restart_keeps_what_waits_for_a_run_that_goes_on`, `a_restart_in_the_middle_of_a_hand_over_says_not_known_and_never_sends_twice`, `a_waiting_message_sent_again_waits_once`, `a_message_with_an_end_is_never_handed_over_whatever_the_file_says`, `a_file_that_cannot_be_read_sends_nothing_and_each_phone_is_told`, `the_words_are_not_in_the_file_after_any_end`, `no_log_or_event_holds_the_words`, and in the sandbox suite `a_chat_cannot_read_or_write_the_waiting_messages` |
| versions | `a_phone_with_no_approval_key_yet_sends_a_plain_send`, `an_older_phone_is_sent_nothing_of_waiting_messages`, `an_older_home_is_sent_a_plain_send` |
| the page | each state of the design, in stories and Vitest; words already in the box are never written over |
| a real iPhone | a message sent, the phone locked, and the chat has it when its turn ends |

## What changes when this is built

| Where | What |
|---|---|
| an amendment to ADR 0135 §4 | what waits outlives a restart; the three actions; *too old* for this kind; a hand-over's start and the end in the kept outcome |
| `docs/plane-format.md` | the row of §4 loses *decided, not yet written*; the kept outcomes' row gains what §4 adds to them |
| `docs/phone-inbox.md` | *Sends a message*: it waits where the chat is at work |
| `docs/phone-app-design.md` | *A message that waits* loses *not built*; the old *Sent · waits for the chat* goes |
| a changelog fragment | what the person sees |
