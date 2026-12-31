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
  another's session record; a chat started again under another number; and a chat whose harness moved to the
  conversation of another chat.
- **A conversation is another chat's** where that chat was in it first in this run, is in it now, or has a
  record that names it. The one that comes has that chat's words, each time it comes. As it leaves or closes,
  that chat has its words. A branch a harness cuts is in the same chat, which has what it had. Of a
  conversation purlis does not know, and of a harness that may be another one in the chat's shell, nothing is
  noted, as before.
- **Words of a chat not known whole** count as words of any chat: every list there is has reached the one they
  are given to.
- **What is kept is ids.** Each list has a random id of its own, and beside it are the ids of the chats it
  reached, in `remembered/marked-chats`. It is on the disk before the words are given. Words that no list
  reached write nothing.
- **Words that are refused leave nothing.** Until it is known, their chat is one that waits, which the next
  start would mark.
- **A list goes from that file in the write that marks its chats.** So a stop in between leaves a list whose
  chats are not known, and never one that looks whole.
- **A list goes only where its bytes have no room.** Past 64 lists of closed chats, and 256 from before the
  start, two are kept as one, which has the values of both and has reached the chats of each. So are lists that
  are the same. Where bytes have no room, two that share a value are kept as one before any list goes, so a value
  that many chats read takes the room of one.
- **The file holds all that is kept in memory**, so a restart on macOS lets go of no list. What many chats told
  is in it once (`v` 2 of `remembered/values`). Only where the open chats alone told more than is kept of all
  together may one be left out, and then what came before counts as unknown.
- **Which goes first:** the lists that reached no chat that is open, then those that reached one that is, and
  last those of which not every chat is known. Of these, a closed chat's list goes before one from before the
  start, and then the oldest goes. So a chat that runs for long is not marked while a list of closed ones can
  go.
- **Where the chats a list reached are not all known**, every chat there is counts as marked as it goes, once
  for all such lists. A chat that begins after is read. That is so where a chat with no id read it, where
  another version of the app wrote the file since, and where the file could not be read or written.
- **At most 8,192 ids are kept of the chats that lists reached.** Past it, lists that reached mostly the same
  chats count as having reached all of each other's. Where no two have a chat in common, the chats of the list
  that reached the most are marked then.
- **A mark goes with the last record of its chat**, and so does its place in each list, as nothing brings that
  chat back: a closed chat's record, and that of a task it worked. A chat that is open keeps both. Where those
  records can't all be read, no mark goes.

## What this changes

- **Looser: of a list from before a restart, less counts as unknown.** Until now letting go of one made every
  chat from before unknown. Now its own chats are marked and the others stay as they are.
- **Stricter: of a list told since the start, more is marked.** Until now letting go of one of a closed chat
  changed nothing for a phone. Now its chats are marked.
- **Stricter on Linux and Windows: a restart marks chats.** What the app masks outlives a restart on macOS
  alone. On the other two every list is let go of as the app ends, so the next start marks each chat that was
  told a value and each that was given its words. A chat that hands out tasks is one of them as soon as a task
  that read a value has reported to it, and so is every task it briefs from then on, before the restart or after.
  A value purlis can no longer mask is not shown. #11179 is to keep the values there too.
- **A mark holds for as long as its chat can be brought back**, and is stricter than the rule for a chat from
  before.

**A file that one chat writes and another reads is not followed.** Where a list from before a restart goes, a
chat that has its values by such a file alone is read as any other. Until now it counted as unknown with the
rest.

**A version of the app that knows neither file, 0.5.1 and older, leaves no trace in them.** What its chats were
told and gave each other while it ran is not known to a later start. So this rule is looser there too: only the
chats known to be reached are marked, where until now each from before counted as unknown.
