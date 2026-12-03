### Security

- A vault read behind an `env -C` or `--chdir` directory, a wrapper's value or a `VAR=` prefix
  that holds a `$(…)` or a backtick (`env -C .charter$(true) cat vaults/f.json`,
  `x=$(case …) cat <vault>`) is now seen by the leak guard, which read the substitution's own
  words as the program. A backtick-only line's words are read through their quotes too, and a
  path opened through zsh's `$name:h`-style modifier is refused as unreadable.
