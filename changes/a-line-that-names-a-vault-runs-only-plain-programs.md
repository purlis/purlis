### Security

- A command line that names a vault path, or `--no-verify` or `-n` with `git commit`, is now
  refused unless every command in it names its program in plain text, with plain words in front
  of it. An expansion, a quote, a backslash, a brace, a glob, a process substitution or an array
  subscript there (`"$@" cat <vault>`, `env$a cat`, `{,} cat`, `a[$i]=1 cat`,
  `< <(true) cat`), or a vault path built from braces or globs (`.charter/{vaults,x}`,
  `.charter/vault*`), is refused as unreadable. Before, each such form needed a rule of its
  own, and each round of review found one more that let a vault read or a hook skip through.
  zsh's `repeat N` and `env -` are now read as the wrappers they are.

### Fixed

- `sudo chown $USER:staff f` and `time scp $HOST:tmp/x .` are no longer refused. A `:` after a
  plain `$NAME` counts as a zsh modifier only when its letter is one of zsh's and no word
  character follows it.
