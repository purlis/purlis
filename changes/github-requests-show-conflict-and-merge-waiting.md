### Added

- **A folder whose GitHub pull request conflicts, or is ready to merge, says so in the Repos
  view.** The merge watch reads how a repository's open pull requests merge in one read, at most
  once each time it reads the repository, and only when that could have changed: a pull request
  that conflicts with its base shows Conflict, and one that merges cleanly and whose recorded
  checks passed shows that merging waits for you, with Merge, or Land the change… on a change's
  branch. Where GitHub has not worked it out, or the read fails, neither is shown (#8855).
