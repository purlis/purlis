### Fixed

- **Removing many finished folders at once no longer queues on the claims lock.** A removal now
  holds the workspace's claims lock only to check the folder's holder and write its mark. It
  runs no git and asks no app while it holds it, so ten removals at once each wait a few
  milliseconds, not seconds (#4293, #8142).
- **A removal stopped by a crash or a full disk after its folder went is finished next time.**
  The next run writes its Removed line, so the removal is listed and its branch can be
  restored (#8142).

### Changed

- **A removal checks the folder again after it marks it, and the branch it deletes can be got
  back.** A chat, a running task or a new link that arrives after a folder is chosen keeps the
  folder. A folder git's own lock keeps is listed with the lock's reason. The terminal's
  `purlis worktree remove --delete-branch` and a chat's removal through the app now write a
  Removed line, and keep the deleted branch's last commit where Restore finds it (#8142).
