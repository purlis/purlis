### Changed

- **CI builds the runner image on a base pinned by digest.** Its Ubuntu packages, `gh` and
  `glab` are `ghcr.io/purlis/purlis-runner-base`, built on `main` and attested, so a pull
  request's or main's test build of the image no longer depends on Ubuntu's archive answering. A
  released runner image is still built from the archive, with the packages of its day, and a build
  that cannot reach the archive now says so as its one cause (#8248).
