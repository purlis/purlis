### Security

- A sandboxed chat's `git clone` of a source under `~/` is now checked for files the sandbox
  does not let it write, as a spelled-out path is. A source only the shell can fill in (a
  variable, a command substitution, `*`, `?`, `~user`) is refused, with how to spell it out; a
  URL, or `user@host:…`, written out as far as its host still runs. A source path holding
  `@[…]` is refused even when the repository named there has nothing to check out.
