### Security

- **A git the line steers by its environment or an alias is refused.** The guards judge a git by
  its words, but a variable that makes git run another program, read other config or work on
  another repository, an alias, a hashed command or zsh's `=name` can turn a git that only reads
  into one that writes. A command that sets such a thing beside a command it runs is now
  refused, wherever it sets it (in front of a command, through `export`, `env`, `eval` or a
  substitution, or behind a precommand modifier or a redirection), and so is a program the line
  computes, a trap or zsh's `chdir` beside a git. Inert settings, such as a `cat` pager or a
  locale, are read as before (part of #7056).
