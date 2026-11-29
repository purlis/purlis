### Fixed

- **A chat being hibernated can no longer be left half-hibernated, lose a line, or start a second
  program.** Closing a chat while purlis is still hibernating it now ends the chat's run in its
  Chat log. Hibernate waits for a line purlis has just typed into the chat, such as a task's
  report, to start its turn, and says why until it has. Restart without the sandbox and Start
  fresh are refused while a hibernation is under way. A hibernated chat whose project settings
  change wakes as a Resume does. A pane no longer shows an earlier "Not hibernated" beside the
  Hibernated band (#7677).
