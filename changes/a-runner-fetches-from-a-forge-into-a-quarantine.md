### Added

- **A pool's runner can fetch a project's commits from the forge into a store no chat reaches**
  (#9362). The runner's host fetches each commit the window proved by its exact hash, checks every
  object, and hands your clone only what it holds. Nothing in the window asks it yet: code still
  reaches a runner over the link until a later change turns the forge source on.
