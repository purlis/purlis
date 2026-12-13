### Fixed

- **A GitHub pull request put in its merge queue is no longer read as refused.** GitHub can
  answer an entry still waiting for its checks with no head commit yet, and purlis read that as
  a refusal while the request sat in the queue and went on to merge. GitHub's
  refusal to auto-merge into a branch no rule protects now reads as "not queued, nothing to wait
  for", in GitHub's words, instead of an unrecognised error (#8842).
