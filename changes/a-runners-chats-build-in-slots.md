### Fixed

- **Chats on a runner take turns building, as chats on your own machine do.** Each used to build as
  wide as the whole runner. How many build at once, and how wide, now follows the runner's memory as
  well as its CPUs, and `CARGO_BUILD_JOBS=2 cargo build` makes one build narrower (#10429).
- **Builds and tests that run programs from the temporary folder work on a runner.** A chat's
  temporary folder there is now on the runner's volume, not in `/tmp`, where a Docker pool lets no
  program run and which took the runner's memory (#10429).
