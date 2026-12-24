# A conversation is followed, 2026-12-24

Amends [ADR 0135](../0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) §2, §3, §4 and
§6, and [its amendment on reading by page](2026-12-22-a-conversation-is-read-a-page-at-a-time.md), for
#10351. The operator ruled on 2026-12-24 that a follow frame is designed to replace reading a
conversation again and again, and that a phone keeps what it last showed in memory only (#10366
waits). The frames, their bytes and the tests are in [`docs/phone-follow.md`](../../phone-follow.md).
Nothing here changes code.

**Client protocol 1.9 and session protocol 1.128 are placeholders**, not yet claimed.

- **A client follows one chat's conversation at a time** (`FollowChat`), in the run it saw. The home
  sends the newest page, then each entry that is new or changed, whole, put in place by its id.
- **A cursor is an epoch and a count.** The count goes up with every change to the conversation. The
  epoch is replaced when the conversation is another one, when the home learns a value to mask, and
  when an entry is taken back.
- **The home goes on from a cursor only where it can say everything that moved in one page.** Otherwise
  it says *start*, and the client drops all it held of that conversation. No gap is silent.
- **What was sent cannot be called back, so it is replaced.** When the home learns a value, it sends the
  newest page again, masked with it. The client drops the older pages, and any page read under the
  epoch before.
- **`ForgetConversations` is a change of the snapshot's stream.** The client then drops each
  conversation it holds in memory and does not follow. A new snapshot does the same.
- **One batch is on its way at a time**, and the next is made from the conversation as it is once the
  link has taken the last. The home queues nothing for a slow client.
- **Following is not a read.** It takes no read slot, and has a limit of its own. It is no action: it
  changes nothing on the home and needs no unlock.
- **The conversation and the snapshot are not in step with each other.** A chat's state, run and last
  turn come from the snapshot alone.
- **Following a chat is not resumed by itself** (§6): the client sends its cursor again.
- **The home says when it has an action** (§4): `Taken`, once the id is on disk and before the act. The
  outcome comes after, as before.
- **A message's entry names its action by the action's own id.** `EntryKind::Sent.act`, a number no home
  has sent, is retired and its name is not used again.
- **The read by page stays** for as long as major 1 does: for earlier pages, for older clients and
  homes, and where the home refuses to follow. A home before 1.9 is never sent `FollowChat`, and a
  client before 1.9 is sent nothing new.
- **The home records that a phone followed a chat, and when**, as it does for a watched screen
  (ADR 0136 §6), and nothing of what it was sent.

## What it changes in other records

- [ADR 0138](../0138-a-phones-conversation-is-built-from-what-purlis-hears-never-from-a-transcript.md)
  (*Protocol 1.5, sketched*) said that a phone follows by reading again, with no follow frame. It now
  follows. Where an entry comes from, and what is never sent, stand as they were.
- [ADR 0139](../0139-a-conversation-is-one-channel-any-client-draws-and-a-phone-sees-a-chats-terminal-as-masked-text.md)
  calls typing client protocol 1.7. Starting a chat takes that number (#10341). Typing takes the next
  free minor if it is ruled on and built. The watched screen's frames do not change.

## What it costs

- A value learned while a person has scrolled back makes the phone read those pages again.
- A long entry that was cut is withheld after any value is learned, as in a read today. A phone that
  follows sees it happen.
- The window holds a count for each entry, and the host one batch for each link that follows.
