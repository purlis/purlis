### Added

- **See who holds the machine's build slots and who waits.** While chats' builds take or wait
  for a slot, the status bar shows a Builds item, such as `3 of 3 · 2 waiting`. Press it for the
  list: what each build runs (`cargo test`) and how long it has held or waited, and, for the
  project in front, its chat and workspace. A row of the project in front goes to its chat;
  another project's build is listed without its chat or project (#9561).

### Changed

- **A quiet task whose build waits for a slot says so.** Its note reads "waiting for a build
  slot (2 of 3)" in place of "may have ended without waking it", on its tab and to the chat that
  asked (#9561).

### Fixed

- **A task's command noted still running is no longer said to have ended without evidence.** A
  task that declared how long it waits, and was then noted as waiting on a command still running,
  no longer gets a second note saying the command may have ended while that time has not passed.
  And when purlis cannot look (`lsof` missing, failing or too slow), a command noted still
  running stays so, for any task (#9648).
