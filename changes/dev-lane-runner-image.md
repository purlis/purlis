### Added

- **A dev-lane runner image, for a pool whose chats build code.** `runner-image/dev.Dockerfile`
  adds Rust at the repository's pinned toolchain (with rustfmt and clippy), a C compiler,
  pkg-config, curl, Node.js and npm to purlis's runner image. Its cargo caches and build
  output stay on the runner's home volume, so a second build is incremental. CI checks that it
  builds a crate as a Docker pool runs it. Each release publishes it beside the runner image,
  as `ghcr.io/purlis/purlis-runner:dev-lane`, signed, attested and pullable with no sign-in, and
  its update manifest names it as `devLaneImage`. A release whose dev-lane image fails still
  ships. Pool setup does not offer it yet, so name it by digest, as a team's own image (#9610).
