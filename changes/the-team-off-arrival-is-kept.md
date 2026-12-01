### Changed

- **A project whose team turned the sandbox off reads its sandbox faster.** Where its committed
  manifest turns the sandbox off, Settings and the sandbox notices read that manifest's history
  once where they read it three times (9 program starts become 3), and not again while the
  project's `HEAD`, the manifest there, the upstream purlis fetched and the repository's grafts
  and shallow file are unchanged (#7901). A change to the shallow file reads it again, and a read
  that git did not fully answer (it did not start, was stopped, refused an ask, or named an
  object missing) keeps nothing, so the next read is a full one. In a shallow clone, the first
  parent of the commit that turned it off being missing is the clone's shape, so that read is
  kept as local until the shallow file, `HEAD` or the upstream changes, or purlis restarts.
