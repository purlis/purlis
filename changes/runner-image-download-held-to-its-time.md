### Fixed

- **Adding a pool no longer waits for ever on a registry that stalls.** The runner image's
  download, when a pool is added, its runner made again or moved to a new image, now ends after
  an hour and says so, and pressing Create again carries on from the parts already downloaded.
  Doctor's own download is held to the same hour, and one that runs out of it is said as slow or
  stuck, not as a registry out of reach. While it runs, Pool setup says "Downloading the runner
  image to {pool}…" with the seconds since Create. The log names it as the step `image_pull`.
