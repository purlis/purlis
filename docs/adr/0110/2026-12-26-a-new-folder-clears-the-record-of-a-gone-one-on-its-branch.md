# Amended 2026-12-26: a new folder clears the record of a gone one on its branch

**Built by #10472.** *Decided in implementation, confirmed by the person on 2026-12-27* (D-10472-5).

**Why.** Git keeps its record of a branch folder that was deleted, and lets no other folder stand
on that branch while it does. Where a removal of purlis's own had locked the record and never came
back to it, git does not even call it prunable. A task on that branch was refused, naming a folder
that was not there.

- **As a folder is cut on a branch that is there already**, here or on a pool's runner, purlis
  clears git's record of a folder of that workspace that is on that branch and is not on the disk.
  Only that record goes: never a global `git worktree prune`, so another gone folder's record
  stays (§3.4's step 12).
- **Purlis's own lock is taken off, and nobody else's.** A record someone else locked may be of a
  folder that is only away, as on a drive that is not mounted: it stays, and the task is refused
  as before.
- **A folder still being removed refuses the task**, as its open mark says: the removal, or the
  next launch's recovery, settles it.
- **A folder of another workspace, or one cut outside purlis, is left as it is**, gone or not:
  only this workspace's own records are purlis's to clear.
- The branch and its commits are not touched. What goes with the record is what git kept of that
  folder alone: what was staged there, and its own reflog. Someone who moved the folder by hand
  keeps its files, and can no longer `git worktree repair` it.
