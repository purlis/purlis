### Added

- **purlis can read a GitHub repo's issues for the item cache.** The first fill takes every open
  issue and the issues closed in the last 90 days. Each later poll reads only the issues that
  changed since the one before. A read asks at most five pages of a hundred, and pull requests are
  left out. GitLab follows in a later release.
