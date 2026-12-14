### Security

- **A git hidden in an expansion's default behind zsh's flags, a subscript or `!`, or in an
  ANSI-C string a process substitution hands a shell, is refused** as written plainly, and so is
  zsh's flagged default standing as the program itself. A `find` or `fd` with many execs is now
  read in time proportional to its length, and a writer anywhere after the first exec of a
  program other than a reader is still refused, as before: a later exec flag may be one of that
  program's own words (#9593, part of #7056).
