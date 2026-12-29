### Fixed

- **A merge that stopped on a conflict can be finished or put back after an earlier rebase.** git
  leaves a `REBASE_HEAD` file behind when a stopped rebase is finished, and purlis took it for a
  rebase still under way. So `purlis worktree update --continue` and `--abort` both refused the next
  stopped merge, and saves and pulls could be held back. purlis now goes by the markers git itself
  goes by. Where neither a merge nor a rebase is stopped, both commands say what they found
  instead (#10850).
