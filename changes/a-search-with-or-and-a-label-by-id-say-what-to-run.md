### Fixed

- **A refused search and a refused `--label` say what to run instead** (#9393). A search of the
  chat's own repo joined with `OR`, `AND` or `NOT` is refused as that, no longer as another
  repo's, and says to run one search for each term. `gh issue create --label` is answered with the
  `gh api` line that adds labels by name.
