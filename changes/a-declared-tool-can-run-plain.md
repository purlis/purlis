### Added

- **A persona's tool can run plain by its own name.** With `plain = true` on the tool, a chat's
  `curl` runs as itself, without reading the vault, and says so on stderr. The tool gets its
  value only through `purlis secret exec`. Adding it asks you to allow the persona's tools again
  (#6883).

### Changed

- **A persona's tool can mark a value `optional`, and a run can leave it out.** A call that
  only reads can take the read token and leave the write token; every other value is still part
  of every run (#6963).

### Fixed

- **A tool run that fails on its vault says which tool it is and where it is declared**, so it no
  longer reads as a refused request (#8262).
