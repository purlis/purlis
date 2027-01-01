### Changed

- **A repo you add from a folder on your machine becomes a full copy of its own.** It keeps no
  file in common with the folder it came from, so it takes that repo's size on disk again, and a
  very large one takes longer to add. `purlis init --adopt` and `purlis init --clone-this-repo`
  do the same.
