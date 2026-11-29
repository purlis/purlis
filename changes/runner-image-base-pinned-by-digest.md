### Changed

- **The runner image is built on a base pinned by digest.** Its Ubuntu packages, `gh` and `glab`
  are now `ghcr.io/purlis/purlis-runner-base`, built on `main` each week and attested, so a build
  of the image no longer depends on Ubuntu's archive answering. Its packages are those of the
  base's last build, at most a week old, rather than those of the day the image was built
  (#8248).
