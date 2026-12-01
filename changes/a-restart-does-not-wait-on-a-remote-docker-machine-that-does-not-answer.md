### Fixed

- **After purlis's window restarts, a pool on another machine that does not answer no longer
  holds up bringing browsers back (#8519).** The check of whether a Docker pool's runner runs
  now gives up after 10 seconds, as a cluster pool's does, and leaves that runner alone.
