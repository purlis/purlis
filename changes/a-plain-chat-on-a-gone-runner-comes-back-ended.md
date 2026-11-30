### Fixed

- **A chat whose pool's runner went while its project was closed now comes back ended.** The next
  launch put it back and started it again on the pool's new runner, though its conversation had
  gone with the old one. It now comes back unstarted at that launch and every one after, its pane
  says it ended with its runner, and a restart is refused, since there is no conversation left to
  resume (#8471).
