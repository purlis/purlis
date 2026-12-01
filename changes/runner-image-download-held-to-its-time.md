### Fixed

- **Adding a pool no longer waits for ever on a registry that stalls.** The runner image's
  download, when a pool is added, its runner made again or moved to a new image, now ends after
  15 minutes and says so, as doctor's fix already did. While it runs, Pool setup says "Downloading
  the runner image…" with the seconds since Create. The log names it as the step `image_pull`.
