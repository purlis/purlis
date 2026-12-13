### Security

- **The merge guard reads a brace in a forge API call as zsh does** (#9562). zsh reads a `..`
  inside an unquoted brace as a range even when the dots are quoted or escaped, so such a
  `gh api` or `glab api` argument is held wherever it could open a word or a flag, as an
  unquoted range is; a quoted comma or brace is still literal text. A line that may turn on
  zsh's `BRACE_CCL` option, which expands a brace with no comma, has every such brace in a
  forge API call read as an expansion. A body, message or filter handed to `gh`, `glab`, `git`,
  `jq` or `echo` that only mentions such an option turns nothing on.
