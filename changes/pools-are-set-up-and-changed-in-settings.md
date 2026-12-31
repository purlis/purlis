### Changed

- **A pool is set up in Settings › Pools, in no tab.** Add a pool… puts New pool in the list and
  its steps where the pool shown was. Close setup puts it away. A pool that is there offers no
  setup again: Open setup and Finish setup are gone, and what they changed is in the pool's own
  Settings (#10265).
- **Settings › Pools is as wide as the other pages.** The list and the pool shown no longer stand in
  the narrow column at the end (#10265).

### Added

- **A pool's price, how its browsers are watched, and how its machine is reached are changed in its
  Settings.** A machine is checked first, and the pool goes on as it was until you trust the key it
  shows. Check and trust again, from the Notice that a machine changed, is there too (#10265).
- **A Linux machine without Docker takes another address or key file in its Settings**, or is
  trusted again after its host key changed, and its chats stay (#10265).
- **A pool can be moved to an image your team built, and back, in its Settings.** purlis checks the
  image first, and chats running now finish on the old runner (#10265).
- **A cluster pool takes a changed kubeconfig, or another context, in its Settings**, where it
  reaches the same cluster under the same operator key (#10265).
- **A pool can stop being compared with the Docker context its address came from**, in its Settings
  (#10265).
- **A pool moved to a machine that has no runner of it says so, with Make the runner again** (#10265).

### Fixed

- **A pool whose runner was removed outside purlis offers only Make the runner again.** It no
  longer says that the runner still works, or offers to update it (#10265).
- **A pool's new address is used at once.** purlis no longer goes on over the SSH connection to the
  machine the pool left (#10265).
