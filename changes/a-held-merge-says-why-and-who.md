### Added

- **A held merge says why it waits, who pushed the head and what the chats said of it.** On its row
  in Asks and in its chat, a merge purlis holds now begins with the rule that held it, names the
  chat that pushed the head, and says whether a chat vouched for that head or said it isn't ready.
  Where purlis can't read its record of the vouches, the row names the file. If one of these changes
  for the worse after your first press, Merge asks you again and says what changed (#10656).

### Fixed

- **A chat whose merge was waiting when purlis restarted is told the Ask was lost**, so it can ask
  again, as it is already told of a push, tag, release or fork (#10656).
