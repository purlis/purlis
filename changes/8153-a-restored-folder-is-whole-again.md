### Added

- **A restored folder is whole again.** A removed branch folder that purlis restores gets back what
  its branch was cut from, what it follows on the remote, and purlis's own files. No chat from
  before the removal still holds it, and a task's finished folder that you restored is not taken
  away again. Where the repo keeps large files with Git LFS, purlis says they are placeholders
  until you run `git lfs pull` (#8153).
