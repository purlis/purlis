# A phone reads a chat only where this computer masks all it may show, 2026-12-28

Amends
[ADR 0138](../0138-a-phones-conversation-is-built-from-what-purlis-hears-never-from-a-transcript.md)
and *Where something is unknown* in
[its amendment of 2026-12-26](2026-12-26-what-the-masks-know-outlives-a-restart.md).

**The decision:** from this version on, a chat that is handed a value and tells the window of one it does
not mask is marked, and a phone reads nothing of a marked chat. It is told to open it on the computer.

- **What is not read:** its conversation, its screen and history, its report and its changes. What a
  list shows of it is a mask: its name, its branch and its line. So is its name in the conversation of
  the chat that started it. So are its asks, where it is named by its number alone: a phone may deny
  one, and one is allowed in the window.
- **Which chats:** one that told the window of a value the window does not mask, or that the project's
  home names as such; one started again in its place; and one that goes on from it, open or closed.
  Where there is such a chat, one of which it cannot be told what it goes on from is taken as one too.
- **Words given to another chat carry it.** Where purlis gives a report, a message, a brief or a task's
  output of such a chat to another, that one is such a chat from then on. These are the ways this rule
  covers.
- **A report that waits keeps whose it is.** One kept for a workspace has its chat's id in its file, and
  the chat that starts there and reads it is judged by that, before it is handed over. Of a file that
  does not say, or whose seal does not hold, it is taken as one of such a chat where there is any. With
  no app there to judge it, it waits, and that chat's next turn asks again. One that a project's home
  handed over is judged as a window is back, by the dispatch's record. Until the home has answered the
  window that is back, its reader waits to be judged, as [the amendment of 2026-12-29 to ADR
  0134](../0134/2026-12-29-a-window-is-given-what-its-home-alone-masks.md) says.
- **What the phone says** is what it says of any chat it can't read: to open the chat on the computer to
  read it. It gives no reason.
- **For how long:** for the chat's life, over restarts, on every platform. A file of their own,
  `remembered/marked-chats`, keeps the ids of these chats, the newest 4,096, and which chat's words went to which, as said below. It
  has no key, as an id is no secret, and a mark is written before anything that rests on it is given.
- **As what a closed chat told is let go of to make room**, the chats it is of are marked, and so is
  each that had their words, or the words of one that had them. Which chat's words went to which is
  kept by their ids alone, in the same file, before the words are given, and only while a value one of
  them may repeat is kept. Chats that told the same are kept as one, with each of their ids. Where it is
  not known who had the words, every chat that began before then counts as one that may repeat it, as by
  the amendment of 2026-12-26.
- **Where a mark may be missing** each chat that began before then is taken as marked: the file could
  not be read or written, or there were more. That is this file's alone: what is unknown by the
  amendment of 2026-12-26 is as it was.
- **Other chats** are read as before.

This is stricter than the rule for a chat from before a start, whose conversation is shown.
