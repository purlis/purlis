### Added

- **See who holds the machine's build slots and who waits.** While chats' builds take or wait
  for a slot, the status bar shows a Builds item, such as `3 of 3 · 2 waiting`. Press it for the
  list: each build's chat, workspace and project, what it runs (`cargo test`) and how long it has
  held or waited. A row of the project in front goes to its chat (#9561).

### Changed

- **A quiet task whose build waits for a slot says so.** Its note reads "waiting for a build
  slot (2 of 3)" in place of "may have ended without waking it", on its tab and to the chat that
  asked (#9561).

### Fixed

- **A task's command noted still running is no longer said to have ended before the time the
  task gave.** A task that declared how long it waits, and was then noted as waiting on a command
  still running, no longer gets a second note saying the command may have ended while that time
  has not passed (#9648).
