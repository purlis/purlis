### Fixed

- **Sending a project's code to a pool's runner no longer crawls** (#9627). Each stream on a
  runner's link was stuck at a 256 KiB window, so a code send moved one window per round trip:
  about 4.5 MiB/s over a local Docker pool and 2.2 MiB/s over SSH. A 2.6 GiB first send took
  about 9 minutes. The window now grows to fit the link, and the same 256 MiB send that took
  57 seconds runs at the link's own speed. Both ends of the link need this version.
