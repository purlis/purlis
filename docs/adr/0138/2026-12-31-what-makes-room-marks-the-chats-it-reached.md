# What makes room marks the chats it reached, 2026-12-31

Amends
[ADR 0138](../0138-a-phones-conversation-is-built-from-what-purlis-hears-never-from-a-transcript.md),
*How long an entry lives* in
[its amendment of 2026-12-26](2026-12-26-what-the-masks-know-outlives-a-restart.md), and
[its amendment of 2026-12-28](2026-12-28-a-phone-reads-a-chat-only-where-this-computer-masks-all-it-may-show.md),
for #10619.

What a chat told the app is kept as one list. A list makes room for others in time, and from then on the
app does not mask what it held.

**The decision:** the app keeps which chats each list reached. As a list is let go of, those chats are
marked, and a phone reads nothing of a marked chat.

- **A list reached a chat** that read what it holds, and one that was given words of a chat it had reached. So
  a chat further down is there too, whichever chat between them has closed.
- **What counts as words given:** a brief, a message, a report and a task's output; a chat resumed from
  another's session record; a chat started again under another number.
- **Words of a chat not known whole** count as words of any chat: every list there is has reached the one they
  are given to. So does a chat its harness moved to another conversation, as purlis is not told whose that was.
- **What is kept is ids.** Each list has a random id of its own, and beside it are the ids of the chats it
  reached, in `remembered/marked-chats`. It is on the disk before the words are given. Words that no list
  reached write nothing.
- **Words that are refused leave nothing.** Until it is known, their chat is one that waits, which the next
  start would mark.
- **A list goes from that file in the write that marks its chats.** So a stop in between leaves a list whose
  chats are not known, and never one that looks whole.
- **Lists that are the same are kept as one**, which has reached the chats of each.
- **Where the chats a list reached are not all known**, what came before the moment it is let go of counts as
  unknown, as by the amendment of 2026-12-26. That is so of that list alone and ends with it. It is so
  where a chat with no id read it, where another version of the app wrote the file since, where the file
  could not be read or written, and past the bounds: 1,024 chats of one list, and 8,192 of all, where the one
  that reached the most is no longer known.

## What this changes

- **Of a list from before a restart, less counts as unknown.** Until now letting go of one made every
  chat from before unknown. Now its own chats are marked and the others stay as they are.
- **Of a list told since the start, more is marked.** Until now letting go of one of a closed chat changed
  nothing for a phone. Now its chats are marked.
- **A mark is for good**, as by the amendment of 2026-12-28, and is stricter than the rule for a chat from
  before.

A file that one chat writes and another reads is not followed, as before.
