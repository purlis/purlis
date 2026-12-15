### Changed

- **A sandboxed chat's cargo builds in a build slot.** In a Claude Code chat, `cargo build`,
  `test`, `check`, `clippy` and the other heavy commands first take one of the machine's build
  slots from the app (3 slots of 4 cores on a 12-core Mac), wait their turn when all are held,
  and run under a jobserver of the slot's width. The slot is freed when the build ends, however
  it ends. A chat waiting says its place in line. Where the app cannot be reached the build runs
  at once, still no wider than a slot. `purlis build-slot <program> -- <args>`
  runs any other build in a slot. Your own terminal, and a command you run with `!`, is never
  slotted (#9561).
