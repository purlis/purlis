### Fixed

- A chat can use `gh pr create` and `gh run download` with GitHub CLI 2.106. purlis refused the
  first query `gh pr create` sends, and a download of a run's artifacts failed. (#8834)
