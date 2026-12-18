### Changed

- **A push that only lacks main's newer CI files is told to merge main.** Before, a branch whose
  own commits touch no CI file was still held as "changes CI files", and you could be asked to
  approve main's older workflow, whenever main had changed a CI file since the branch last merged
  it. Now nobody is asked: the chat is told that main has newer CI files, and the command that
  merges it. The push is not sent until then. A CI file the branch changes, adds or removes itself
  is held for your approval as before.
