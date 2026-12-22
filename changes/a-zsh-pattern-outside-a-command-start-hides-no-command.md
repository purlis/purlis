### Security

- **A `#` in a pattern zsh reads where no command starts no longer hides the rest of the line
  from the guards.** zsh opens a `[[ … ]]` in more places than a command's start, and reads the
  word after a redirection's `&` or `|`, or after a here-string's `<<<`, as its target, however
  many blanks stand before it, with any `#` glued to it. The guards now read both as zsh does,
  so a merge, a branch move or a write later on such a line is refused wherever it is refused
  written plainly (#9844).
