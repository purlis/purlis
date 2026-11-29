### Fixed

- **A branch moved ahead under its folder no longer reads as uncommitted work.** When a
  branch's folder still held the commit it last checked out and the branch had since been moved
  ahead with `git update-ref`, purlis listed every file the move changed as uncommitted, and
  would not remove or tidy away the folder. It now sets that difference aside, but only when
  the folder's index matches exactly one of the branch's nearest commits (up to 16 back along
  its first parents). An edit in the working tree, a new file, and a staged change that matches
  no such commit still stop the removal. A staged undo of the branch's own recent commits
  (`git revert -n`, say) matches one of them, so it counts as clean: what it undoes is in
  history and can be undone again (#8089).
