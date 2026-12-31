### Fixed

- **A pool chat's `purlis worktree add` finishes.** A chat on a pool starts with only its
  branch's tip, and the fetch before a new branch folder was cut asked the forge for every branch,
  each with its whole history, so on a large repository it ran out of time. In a clone that holds
  only part of its history, purlis now fetches just the branch the folder starts from and the
  name of the branch it makes, and only their tips.
