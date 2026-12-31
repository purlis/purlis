### Fixed

- **A pool chat's `purlis worktree update` and `push` finish.** A chat on a pool starts with only
  its branch's tip, and every update and push in its branch folder used to ask the forge for every
  branch. git then sends each one's whole history, so on a large repository it stopped at 120 s.
  In a clone that holds only part of its history, purlis now fetches just the base and the
  folder's own branch, and only their tips. An update then fetches more of their history, in
  steps, only until it reaches the commit where they part.
