### Security

- A sandboxed chat's `git clone` of a source under `~/` is now checked for files the sandbox
  does not let it write, as a spelled-out path is. A source only the shell can fill in (a
  variable, a command substitution, `*`, `?`, an unquoted `[…]` or `{…}`, `~user`) is
  refused, with how to spell it out. A quoted `[…]` or `{…}` is part of the name, except on a
  line that runs `eval`, which reads the words again. A URL, or `user@host:…`, written out as
  far as its host still runs. A source path holding `@[…]` is refused even when the
  repository named there has nothing to check out.
- `git clone` options are read as git reads them: bundled short options, any start of a long
  option's name that git accepts, `--end-of-options`, and the last of an option and its
  negation. A clone that writes no working tree (`--no-checkout`, `--bare`, `--mirror`, or
  any start of their names) still runs. An option purlis cannot read as git does is refused,
  with a note to spell it out in full.
