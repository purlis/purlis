### Fixed

- A chat in a plane with many branch folders no longer asks before every command in Claude Code's auto mode. purlis held each branch folder's `.git` from Claude Code's Edit tool by a pair of rules of its own, so a plane with hundreds of folders wrote thousands of rules. That took a chat's settings past the size auto mode can check, and every command fell back to asking. One rule per `.worktrees` folder now holds them all, and the sandbox still pins each folder's `.git` by its own path (#8532).
