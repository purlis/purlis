### Fixed

- **A Docker pool's runner follows a dev desktop to its own version again.** A desktop on the
  dev channel that was one build behind never found its own version's runner image, so its
  pool stayed on an older runner and a sign-in from the window was refused for good. Each dev
  build now keeps its own manifest on the `dev` release, and a pool made in Pool setup starts on
  the desktop's version. Where a sign-in is refused because the runner runs another version,
  the sign-in offers **Replace the runner…**, which asks first, then starts a runner of this
  version beside the old one and signs in again; where no image of this version is known, it says why (#8650).
