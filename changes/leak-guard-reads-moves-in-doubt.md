### Security

- The leak guard reads a change of folder the shell may not make both ways, where it matters:
  a `cd`, `pushd` or `chdir` that may fail, one behind another command's answer (`… && cd`),
  one that may not be the shell's own (a `cd` named by its path, or a line that may disable the
  builtin or define a function or an alias of its name), a move back by `~-` or `$OLDPWD`, a
  word that names a place on the directory stack by its number (`~1`, `~+1`), and a move under
  a `CDPATH` or a `HOME` the line sets. Where the shell may then stand in or near the state
  folder, a later read is refused as if the shell may stand anywhere it could have reached.
  Between folders outside it the move is followed as one that ran, so everyday lines stay
  allowed however long they run: a glob that cannot match the state folder (`cd a*`) and a
  folder whose name only holds its letters count as outside it, unless the line lets a glob
  match a dot folder (`dotglob`, `globdots`, `GLOBIGNORE`, a `(D)` qualifier, zsh's `-4`, or
  an option or a variable's name the line builds from an expansion).
- Everyday moves wrapped in an `if`, a `for`, a `while` or a `{ … }` group that come back to
  where they started, such as `for d in a b; do (cd crates/$d && cargo test); done`, are
  allowed however often they repeat, where they were refused as too deep after a few repeats. A
  subshell right after `then`, `do`, `else` or `!` is read as one. A body is not read straight
  through where the condition of its `if`, `while` or `until` moves, since the body may then not
  run, or where a command in it is not spelt out (`$b`, `eval`), since it may be a `break`.
- A `popd` or a `cd -` may fail too, and is read both ways where it matters. What leaves a move
  in doubt is read from the words as the shell reads them, so quoting no longer hides it, and a
  name like `JAVA_HOME` no longer counts as setting `HOME`. A line that runs `eval`, sets a
  shell option that changes where `cd` lands (`cdablevars`, `autopushd`, `autocd`), names a
  zsh named directory, or rewrites `$OLDPWD` or `$PWD` has every relative read refused. So
  does `$HOME`, `$PWD` or `$OLDPWD` through an operator (`${OLDPWD%/}`) where it names a place
  a move, a read, a copy or a link takes, or where the line may carry it on to one (a variable
  given it and read later, `$_`, `read`, `for`, `set --` or a function's arguments). In a
  heredoc body, `echo` text, a `grep` pattern or a variable's value the line never reads, it no
  longer refuses the line.
