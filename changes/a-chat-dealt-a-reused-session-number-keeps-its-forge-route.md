### Fixed

- **A chat keeps its forge route when its session number was another chat's a moment before.**
  If a chat's program ended while a new chat was still opening, and the session host then gave
  the new chat that same number, the new chat could lose its forge route as if its own program
  had ended. purlis now tells an ended program apart by the run the number was given to, and
  still stops the route of a chat whose own program ended before it opened (#10222).
