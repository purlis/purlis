### Added

- **A dev-lane runner image, for a pool whose chats build code.** `runner-image/dev.Dockerfile`
  adds Rust at the repository's pinned toolchain (with rustfmt and clippy), a C compiler,
  pkg-config, curl, Node.js and npm to purlis's runner image. Its cargo caches and build output
  stay on the runner's home volume, so a second build is incremental. CI builds it and checks
  that it builds a crate as a Docker pool runs it. It is not published yet, so build it and name
  it by digest, as a team's own image (#9610).
