### Added

- **A Repos view row shows its folder's last commit.** Each folder on a branch shows the commit
  its branch is at, with its subject and time, read from the repository's own files. Merge when
  checks pass now works on such a row, and merges only at the commit the row shows. A row's
  recorded checks count only when they ran on that same commit.
