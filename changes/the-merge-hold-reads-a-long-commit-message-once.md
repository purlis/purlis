### Fixed

- **A long commit message or pull request body is checked in half the time.** The merge hold
  read a line through the release floor again on each of its readings, though the floor had
  already read it on every one of them: a 64 KiB commit message in a heredoc was read sixteen
  times where eight readings differ, and on a busy machine the Bash hook could run out of its
  time and refuse it. Each reading is now read once per check, and nothing is let through that
  was refused before (#10081).
