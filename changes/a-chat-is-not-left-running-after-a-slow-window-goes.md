### Fixed

- **A chat no longer stays running after a slow window closes.** If the window took too long
  to answer a line and then closed, the session host could drop a later line with the same
  words, such as a second end of turn, and leave the chat running. A window that closed while
  a line was being handed to it could also leave the host waiting for that window, so a wait
  on a chat's own background work never ran out (#2244).
