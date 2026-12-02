### Fixed

- **The explorer's Remove no longer deletes files git ignores.** Removing a branch folder
  from the explorer used to delete files git ignores along with the folder, such as a
  `.env` or your notes. Now a folder holding anything that is not finished is kept, and the
  refusal says what kept it. That includes an ignored file that no build writes. The folder
  is judged once more just before it goes, so a change made while it is being removed keeps
  it too. The Remove also checks which chat holds the folder, or stands in it, while it
  takes the folder. It records the removal like the other removals do, and the folder's
  branch stays (#8005, #8020).
- **A chat's prune keeps a folder another open chat is working in.** It used to see only
  the folders open chats had claimed, so it could remove a folder a chat was working in
  without a claim on it.
