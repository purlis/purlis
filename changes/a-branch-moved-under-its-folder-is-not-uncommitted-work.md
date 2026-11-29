### Fixed

- **A branch moved ahead under its folder no longer reads as uncommitted work.** When a
  branch's folder still held the commit it last checked out and the branch had since been moved
  ahead with `git update-ref`, purlis listed every file the move changed as uncommitted, and
  would not remove or tidy away the folder. It now sets that difference aside, but only when
  the folder's index still matches that commit exactly and the commit is in the branch's
  history. A real edit, staged or not, and a new file still stop the removal (#8089).
