### Changed

- **`purlis worktree prune` deletes a branch only where its commits reached its base.** A branch
  whose pull request closed without merging, or merged into another base than its own, now stays
  when its folder goes, on both of prune's paths, and its dry run says it is kept. A branch on
  its base is deleted even when the clone stands on another branch. Every branch purlis deletes
  keeps its last commit under `refs/purlis/removed/<id>` in the clone, so it can come back
  (`git branch <name> refs/purlis/removed/<id>`), and a branch open in any folder is never
  deleted. A chat's own git may not write or delete under `refs/purlis/`.
