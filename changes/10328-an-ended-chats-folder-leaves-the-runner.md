### Changed

- **An ended chat's branch folder leaves a pool's runner once its work is on your computer
  (#10328).** The runner checks the folder first. It stays while a chat or a program is in it, and
  while it holds anything your computer does not have, such as an uncommitted change, a newer
  commit, a stash or an ignored `.env`. A runner of an earlier version keeps its folders.

### Fixed

- **A second task on a branch now starts on the runner that had the first one, once the first has
  ended and its commits are on your own branch (#10328).** Before, the first task's folder was in
  the way and the start was refused. Where that folder has to stay, the refusal says what it still
  holds.
