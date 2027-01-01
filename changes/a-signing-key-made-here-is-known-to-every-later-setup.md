### Changed

- **A second pool in a cluster you set up asks for no key.** purlis keeps which signing keys it made
  in which cluster, so a later setup pins the key of its own making without a paste. Any other key
  is still asked for.
