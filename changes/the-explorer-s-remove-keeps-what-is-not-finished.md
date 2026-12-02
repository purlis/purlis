### Fixed

- **The explorer's Remove no longer deletes files git ignores.** Removing a branch folder
  from the explorer used to delete files git ignores along with the folder, such as a
  `.env` or your notes. Now a folder holding anything that is not finished is kept, and the
  refusal says what kept it. That includes an ignored file that no build writes. The folder
  is checked once more just before git removes it. The Remove also checks which chat holds
  the folder, or works in it, while it takes the folder. It records the removal like the
  other removals do, and the folder's branch stays (#8005, #8020).
- **The explorer no longer removes a folder in a repo whose git settings name a program.**
  For a repo whose settings name a filter or driver, the Remove keeps the folder and says to
  remove it from your own terminal or take the setting out of the repo, as a task's Discard
  does.
- **A chat's prune keeps a folder another open chat is working in.** It used to see only
  the folders open chats had claimed, so it could remove a folder a chat was working in
  without a claim on it. It now checks who is open again before each folder, so a chat that
  claims a folder while the prune runs keeps it.
