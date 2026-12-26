### Fixed

- **A push waiting behind another command's long fetch now says so and keeps waiting.** When
  `purlis worktree push` or `purlis worktree update` ran in a branch folder or clone where another
  one was still fetching, it waited in silence, then stopped after 11 minutes with "did not
  answer", although the app still went on to run it. Now it says what it is waiting for, repeats
  that every few minutes, and runs once the other command is done (#10527).
