### Added

- **The app keeps each watched GitHub repo's issues in the item cache.** Each repo the merge
  watch reads also reads its issues: the first time, every open issue and those closed in the
  last 90 days, at most five pages each round, then only what changed since. It also keeps what
  you may do in the repo, push and triage, for the Work view. No chat can read or write the
  cache. `purlis doctor` has an `item cache` row when a repo's listing had rows purlis could not
  read as issues. GitLab projects are filled once GitLab's listing lands.
