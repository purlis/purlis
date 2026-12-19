### Fixed

- **Commits made on a pool come home from a big repository** (#9793). When a workspace that runs
  on this machine sent a task to a pool, the first fetch back asked for the repository's whole
  history, which was refused past 1 GiB, and asked again each time you came back to the window.
  Now it asks only for what the pool made. A fetch that is still refused as too large is not
  asked again until something changes, and the Inbox says once which limit it hit and what to do.
