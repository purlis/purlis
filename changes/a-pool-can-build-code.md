### Added

- **A Docker pool can build code.** Pool setup's Options and the pool's row in Settings › Pools
  offer *Runs chats* (about 0.5 GB) and *Runs chats and builds code* (about 2 GB), purlis's image
  with Rust, Node and a C compiler, and `purlis pool add --builds-code` does the same. An update
  moves each pool to the same kind of image. Where a release has no image that builds code, the
  pool stays on the one it has and its row says so. Changing the choice makes a new runner
  beside the old one, which keeps its chats until they end (#9610).
