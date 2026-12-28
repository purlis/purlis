# An open resolve is said at once and waits for its chat, 2026-12-28

Amends
[ADR 0141](../0141-a-save-holds-back-what-looks-like-a-secret-and-saves-the-rest.md), items 15 and
16, for #10580 and #10581.

- **An open resolve has its Inbox entry at once**, not after a day. No save reaches the team while
  it is open, which the approved design says in red, in the title bar and as a dot on Notices. The
  entry says since when once the resolve has been open for a day.
- **The resolve folder is not made again while a chat started to settle it is open**, even where no
  file in it was edited: the chat may have read the files and written none yet. The folder is said
  to be out of date, and Continue brings the newer commits in. Once the chat closes, the next fetch
  may make the folder again.
- **A key's system notification is sent once while the key is held, restarts included.** purlis
  keeps the file and the kind of key it told of, and never the value or a hash of it.
