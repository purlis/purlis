### Fixed

- **A chat on a pool's runner can push again after you approve its CI-file push.** Its branch stayed
  on the commit it had asked to push, which is not the one the forge made of it, so purlis refused
  each later push. Its next `purlis worktree push` or `purlis worktree update` now puts the branch
  on the forge's commit first, with anything the chat committed since on top (#10487).
