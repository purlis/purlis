### Changed

- **The scan before a commit or a push reads text in UTF-16.** Some Windows programs save text that
  way, and git shows it as binary. A secret that a commit adds to such a file is now named, as in any
  other text (#10573).
