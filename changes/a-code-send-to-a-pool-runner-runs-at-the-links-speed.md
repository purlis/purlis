### Fixed

- **Sending a project's code to a pool's runner is much faster** (#9627). Each stream on a
  runner's link was held to a 256 KiB window, so a send moved one window per round trip: about
  4.5 MiB/s over a local Docker pool and 2.2 MiB/s over SSH, so 10 minutes or more for a first
  send of 2.6 GiB. A stream's window now grows with the link, up to 8 MiB. A send speeds up once
  the runner runs this version, and a fetch back speeds up once this machine does.
