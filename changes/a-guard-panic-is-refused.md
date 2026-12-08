### Fixed

- **A command the guard crashed on is judged again.** One way of writing a command made the
  guard crash before it answered. The crash already refused the call, so nothing ran, but the
  refusal never said why. The guard now reads that command, and any crash anywhere in the
  guard still refuses the call.
