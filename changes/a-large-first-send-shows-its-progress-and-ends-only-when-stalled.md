### Changed

- **A large first send of code to a pool's runner shows how far it has got.** While a chat
  starts, Start chat says how many MiB of the project's code have gone to the runner, and that
  the runner is taking it in once it all has. A send that keeps moving runs to the pool's
  *Longest code send*; one where nothing moves for 30 seconds now ends at once, saying it stalled
  and how much had gone, instead of waiting out that whole limit. The step's log line names the
  new cause `stalled`. A send given up on is never taken
  short by a runner of this version: the window names its bundle's length (session protocol
  1.102).
