### Fixed

- The guards that look for a live substitution now read a command with many heredocs in time
  proportional to its length. They used to copy the whole rest of the command for each heredoc,
  so a long line of heredocs took seconds to check (#8758).
