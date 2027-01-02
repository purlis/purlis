### Changed

- **One allowlist answers for every scan.** An entry committed in `.purlis-scan-allow.toml` now
  lets its value through a project's save too, as it already did in a commit and a push. Each
  value in a file is asked about on its own, so an allowed one no longer hides another. No save,
  of the project or of a repo, takes a change to the allowlist itself: it is held back and named,
  and you commit an edit of your own from your own terminal (#10575).
