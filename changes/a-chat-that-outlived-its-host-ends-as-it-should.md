### Fixed

- **A chat that outlived a restart of its session host ends like any other.** One that finished
  while purlis was closed shows as done, not failed. Closing one that ended with its host also
  deletes what purlis kept to undo its turns (#10514).
