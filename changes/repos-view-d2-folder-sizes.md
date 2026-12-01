### Added

- Each branch folder's size is measured in the background and kept: once after a project opens, then again 30 seconds after work in the folder settles, at most every 10 minutes per folder while the Repos view is closed. Nothing is measured while every window is hidden. `purlis worktree prune --dry-run` shows each folder's last known size.
