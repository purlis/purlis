### Fixed

- **Code that a pool's runner refuses no longer breaks another branch's history there.** When a
  send was refused while `purlis worktree update` was fetching in the same repo, purlis could drop
  what git had just recorded for that fetch, and the fetched branch's history then ended in a
  missing commit. It now takes back only what the refused send added. A transfer that names a
  branch at something other than a commit is refused whole, in both directions (#10490).
