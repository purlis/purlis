### Fixed

- **After purlis's window restarts, a cluster that does not answer no longer holds up bringing
  browsers back (#8508).** The check of whether a cluster pool's runner runs now gives up after
  10 seconds and leaves that runner alone, as it already did for a Docker pool after 20.
