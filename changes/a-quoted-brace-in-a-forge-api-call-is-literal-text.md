### Fixed

- **A brace in quotes in a `gh api` or `glab api` call is literal text** (#9562). A quoted
  `--jq` filter that builds an object (`--jq '{number, title}'`) is no longer refused as a
  possible merge: the merge guard reads its braces as the shell does, and no shell expands a
  brace in quotes. An unquoted brace that could make a flag is still held.
