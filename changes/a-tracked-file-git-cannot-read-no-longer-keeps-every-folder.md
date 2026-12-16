### Fixed

- **One tracked file git cannot read no longer keeps every branch folder.** Before a branch
  folder is removed, purlis looks for links into it from the others. Where `git status` fails
  in one of them, purlis now reads only its untracked and ignored files, so a file git cannot
  open there no longer refuses every removal.
