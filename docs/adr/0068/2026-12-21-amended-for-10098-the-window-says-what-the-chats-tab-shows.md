# Amended for #10098: the window says what a phone's Chats tab shows, 2026-12-21

Amends ADR 0068 §5 as amended for #9913 ([a phone reads what its screens show](2026-12-19-amended-for-9913-a-phone-reads-what-its-screens-show.md)),
for [ADR 0135 as amended today](../0135/2026-12-21-the-snapshot-carries-what-the-chats-tab-needs.md).

- **The window's summary of a project says what the Chats tab shows of each open chat**
  (session protocol 1.121, `phone_summary`'s `about`): its workspace, the chat that started it,
  whether it is a task, its persona and harness, and, only where a read of the chat would be
  sent, its last line and its branch. The host carries them on each chat it lists (client
  protocol 1.4), with the chat that started it, and the chat that asks on each ask, named by the
  id it lists them by.
- **Names are masked as a project's is.** A workspace is named by the name it is filed under only
  where masking leaves that name whole, so it is one a phone could start a chat in.
- **A chat's line is the first line of what the window heard it say since this start**, masked,
  as a finished chat's is, and only where a read of the chat would be sent. A branch is named on
  the same condition.
- **The host lists each project a window gave a summary of**, as the snapshot's projects.
- **Older ends work both ways.** A host before 1.121 reads a summary without `about`, as any later
  minor's field is read, and a window before 1.121 sends none, so the host says nothing of it to
  its phones.
