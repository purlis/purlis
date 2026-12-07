### Added

- **A pull request merged on the forge makes its branch folder due.** When the merge watch reads
  that a repo's own request closed, purlis fetches the repo once and reads again only the folders
  on that branch, asking the forge about each of them. A folder is finished only when its own
  commits are inside the merged request, so a fork's request or the same branch name in another
  repo finishes nothing (Repos view C3.1, #8166).
