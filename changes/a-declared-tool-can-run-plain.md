### Added

- **A persona's tool can run plain by its own name.** With `plain = true` on the tool, a chat's
  `curl` runs as itself, without reading the vault, and says so on stderr. The tool gets its
  value only through `purlis secret exec`. Adding it asks you to allow the persona's tools again
  (#6883).

### Changed

- **A run of a persona's tool can ask for only some of its values.** A call that only reads can
  take the read token and leave the write token (#6963).

### Fixed

- **A tool run that fails on its vault says which tool it is and where it is declared**, so it no
  longer reads as a refused request (#8262).
