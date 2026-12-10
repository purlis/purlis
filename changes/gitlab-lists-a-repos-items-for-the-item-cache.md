### Added

- **purlis can read a GitLab project's issues for the item cache**, as it does a GitHub repo's.
  The first fill takes every open issue and the issues closed in the last 90 days, each later
  poll reads only the issues that changed since the one before, and a read asks at most five
  pages of a hundred.
