### Fixed

- **A GitLab merge request is never merged past a merge train purlis cannot see.** When GitLab's
  answer for a project leaves out whether it has a merge train (a token that cannot read its
  settings, or a tier that does not report trains), purlis no longer reads that as "no train" when
  it merges or asks GitLab to merge when the pipeline passes. It leaves the request open for you to
  land, as `purlis change land` already did. A self-managed GitLab Community Edition, which has no
  merge trains, still lands on its own.
