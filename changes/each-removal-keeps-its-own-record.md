### Changed

- **Each removal of a branch folder keeps its own record.** `purlis worktree prune` at your own
  terminal now writes a record of each folder it removes in purlis's data folder, holds a lock on
  it while it acts, and marks the folder as being removed, so a crash or a full disk leaves a
  removal that purlis can finish or put back. Where purlis cannot write that record, the prune
  and `purlis worktree remove` remove nothing and say "purlis could not write its own records".
  With no data folder on this machine, a prune removes as before, keeps every branch and says the
  folder cannot be restored (map #7990, A2.1, #8140).
