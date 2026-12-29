# A phone reads a chat only where this computer masks all it may show, 2026-12-28

Amends
[ADR 0138](../0138-a-phones-conversation-is-built-from-what-purlis-hears-never-from-a-transcript.md)
and *Where something is unknown* in
[its amendment of 2026-12-26](2026-12-26-what-the-masks-know-outlives-a-restart.md).

**The decision:** a phone reads of a chat only while this computer masks every value that chat was
handed. Of any other chat it is told to open it on the computer.

- **What is not read:** its conversation, its screen and history, its report and its changes. The line a
  list shows of it is a mask, and so are its asks: a phone may deny one, and one is allowed in the
  window.
- **Which chats:** one that was handed a value this computer does not mask; one started again in its
  place; and one that goes on from it. Where there is such a chat, one of which it cannot be told what
  it goes on from is taken as one too.
- **Words given to another chat carry it.** Where purlis gives a report, a message, a brief or a task's
  output of such a chat to another, that one is such a chat from then on.
- **What the phone says** is what it says of any chat it can't read: that it may hold a secret purlis
  can't mask, and to open the chat on the computer.
- **For how long:** for the chat's life, over restarts. `remembered/values` keeps the ids of these
  chats and nothing else of them, the newest 4,096, and is marked and written as it is for a value
  learned. Past that number, what came before is unknown, as it is past the file's other bounds. Where
  no file is kept, each start is as the amendment of 2026-12-26 says.
- **Other chats** are read as before.

This is stricter than the rule for a chat from before a start, whose conversation is shown.
