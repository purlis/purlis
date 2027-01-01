### Fixed

- **A pool set up for Docker on another machine over TLS is made on that machine** (#11242). Pool
  setup made it with this machine's Docker instead when you pressed Trust this machine only and then
  Create the pool, and said nothing. A pool set up that way before is on this machine: remove it and
  add it again.
