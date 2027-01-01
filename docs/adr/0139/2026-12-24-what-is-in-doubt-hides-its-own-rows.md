# What is in doubt hides its own rows, 2026-12-24

Amends
[ADR 0139](../0139-a-conversation-is-one-channel-any-client-draws-and-a-phone-sees-a-chats-terminal-as-masked-text.md)
§2 and [its step one as built](2026-12-23-step-one-as-built.md), for #9917. Which chats a phone reads
is [ADR 0138's, as amended the same day](../0138/2026-12-24-a-phone-shows-chats-by-default.md).

One row in doubt made a whole screen, a whole report or the whole list of changes one no phone is
shown. In a long chat something is nearly always in doubt, so the phone showed nothing of it.

## A screen, and a page of history

- **A row in doubt is hidden whole, and the other rows are shown.** A row is in doubt where the
  second search finds anything on it that no mask hides, or where it holds a control character
  other than a tab.
- **The rows beside a row in doubt that may be more of it are hidden with it**: the row before it,
  and each row after it, while they hold one word and nothing a credential is not written in. A
  blank row, or one of several words, ends it.
- **A private key hides every row from its first line to its last**, or to the edge of what is read
  where one of them is not there. Rows that look like a key's body are hidden too.
- **What is left is searched again as though the hidden rows were blank**, until nothing more is
  found.
- **Nothing is shown** where eight looks do not reach that, where a column is more than is
  searched, or where purlis could not remember a value it read.
- **A screen that is slow to look through is looked at less often**: the next look waits four times
  as long as the last one took, for a value learned meanwhile too. One not looked through in five
  seconds, or a page of history in ten, is not shown.

## A report, and a file's change

- **A line in doubt is hidden whole, and every line stands where it stood.** A line is in doubt
  where a stretch to mask runs over its end, or where it is coloured. The masks look at the text
  without its colours, which is the text as it is drawn.
- **The whole text is in doubt** where it holds any other control character, or where the masks still
  find something in what is left. A report is then not shown. A file's change shows each of its lines
  as a mask, and the other files are shown.
- **The changes are too large** where the time there is passes, and nothing is looked for after it.
- **The one line a list shows of a chat** is a mask where that line is in doubt, or where the list's
  lines took longer than five seconds together, and the chat stays in the list.
- **A report** not masked in ten seconds is not shown.

An entry of a conversation is still withheld alone, as ADR 0138 has it.
