### Fixed

- **Add pool starts a new pool, at its first step.** It no longer reopens the last pool's
  unfinished setup. A pool whose setup isn't finished says so on its row in Settings › Pools,
  with Finish setup. A pool that has started a chat counts as tried. The Pool step names the
  machine its runner is on, so a pool on another machine no longer says "this machine's Docker".
  Try it measures this workspace's code and offers to raise the pool's code limit when the code
  is over it (#9925).
