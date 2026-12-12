### Security

- **The guards read git's options as git does, and a command behind a filled assignment as the
  command it is.** `git branch` and `git tag` are read as listings only where git's own parser
  would list (`git branch -v` given a name makes that branch), `git config` and `git apply` only
  with options known to read, and a braced word or a variable among the words of a git that may
  write counts as a write. A git or a move after an assignment that a substitution fills in
  (`x=$(…) git …`, `x=$(…) cd …`) is read as the command it is, and a move inside a subshell or a
  substitution is followed to the git after it there (part of #7056).
- **A command that defines a shell function whose body may write is refused.** The guards do not
  read a function's body, so a write in one was not judged as the same write written plainly. A
  command that defines a function anywhere the guards read (the line, a text it hands `eval`,
  `source` or a shell, a here-string, a substitution) is now refused where it runs a git that may
  write, names gh, glab, hub, jj or purlis, or runs a program it does not spell, with one
  sentence: write the commands plainly on the line, without the function. A git in a body counts
  as a read only strictly: one of a short list of reads (`status`, `log`, `diff`, `show`,
  `rev-parse`, `config --get` and the listing forms of `branch`, `tag`, `remote` and `stash`),
  run as git itself, with no pipe, no redirect and no assignment in front, on a command that sets
  no variable, option or alias anywhere. Any other command that defines a function is read as
  before (part of #7056).
