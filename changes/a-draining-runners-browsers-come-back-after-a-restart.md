### Fixed

- **After purlis's window restarts, a browser left on a runner being replaced, or on a pool none
  of whose chats came back, now comes back under its chat or is closed (#8484, #8485).** Before,
  such a browser kept running with no row or tab. A pool's runner that is suspended or idle is
  not woken for this: what it runs is taken back by a later restart that finds it running.
