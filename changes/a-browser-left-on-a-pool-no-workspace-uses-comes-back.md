### Fixed

- **After purlis's window restarts, a browser left on a pool that none of the project's workspaces
  runs its chats on any more now comes back under its chat or is closed (#8507).** Before, it kept
  running with no row or tab. A pool's runner that is suspended or idle is not woken for this.
