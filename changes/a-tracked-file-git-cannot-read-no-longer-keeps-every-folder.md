### Fixed

- **One tracked file git cannot read no longer keeps every branch folder.** Before a branch
  folder is removed, purlis looks for links into it from the others. That look now reads only
  untracked and ignored files, so a file git cannot open in another folder no longer refuses
  every removal.
