### Changed

- **One allowlist answers for every scan.** An entry committed in `.purlis-scan-allow.toml` now
  lets its value through a project's save too, as it already did in a commit and a push. Each
  value in a file is asked about on its own, so an allowed one no longer hides another. A change
  to the allowlist itself is saved only when you press Save (#10575).
