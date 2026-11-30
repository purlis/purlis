### Changed

- **A push that only lacks main's newer CI files is told to merge main.** Before, a branch whose
  own commits touch no CI file was still held as "changes CI files" and refused for want of a
  second sign-in, whenever main had changed a CI file since the branch last merged it. Now purlis
  says that main has newer CI files and names the command that merges it,
  `purlis worktree update --merge --base origin/main`. Nobody is asked, and the push is not sent
  until the merge. A CI file the branch changes, adds or removes itself is held for your approval
  as before.
