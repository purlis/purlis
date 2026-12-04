### Security

- The leak guard reads a change of folder the shell may not make both ways, where it matters:
  a `cd`, `pushd` or `chdir` that may fail, one behind another command's answer (`… && cd`),
  one that may not be the shell's own (a `cd` named by its path, or a line that may disable the
  builtin or define a function or an alias of its name), a move back by `~-` or `$OLDPWD`, a
  word that names a place on the directory stack by its number (`~1`, `~+1`), and a move under
  a `CDPATH` or a `HOME` the line sets. Where the shell may then stand in or near the state
  folder, a later read is refused as if the shell may stand anywhere it could have reached.
  Between plain folders outside it the move is followed as one that ran, so everyday lines
  stay allowed.
- Everyday moves wrapped in an `if`, a `for`, a `while` or a `{ … }` group that come back to
  where they started, such as `for d in a b; do (cd crates/$d && cargo test); done`, are
  allowed however often they repeat, where they were refused as too deep after a few repeats. A
  subshell right after `then`, `do`, `else` or `!` is read as one.
