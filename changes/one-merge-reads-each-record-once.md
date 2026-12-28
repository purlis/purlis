### Fixed

- **A task's branch is no longer taken for its asking chat's while a task record can't be
  opened.** purlis used to pass over such a file without a word. Now it carries no merge and no
  push of another chat's branch on the strength of the records until the file is gone or opens.
  A merge also asks whose the branch is once, and reads only that task's record and the running
  ones, however many tasks the project has run (#10639).
