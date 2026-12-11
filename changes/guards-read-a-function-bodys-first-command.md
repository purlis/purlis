### Security

- **Every guard reads a function's body as the commands it is.** The shell reader now hands a
  function's header out as a segment of its own, in every spelling bash and zsh take (with or
  without `function`, several names, a `( )` body, zsh's one-command body, a brace glued to the
  first command, nested definitions), so each guard reads the body's commands as plain commands.
  A body is read again from each new place its function is called from, and text that only looks
  like a definition (code in a heredoc) is read as before. A move inside a body moves only the
  rest of the body; where the function is called, the line goes on from where the body left it. A move inside a subshell or a substitution is followed to
  the commands after it there, and the shell is again where it was once it closes. A git after
  an assignment that a substitution fills in is read as the command it is. `git branch` and
  `git tag` are read as listings only where git's own parser would list, `git config` and
  `git apply` only with options known to read, and a braced word or a variable among the words
  of a git that may write counts as a write. The read-only reading of a substitution's commands
  holds only where every git on the line only reads. A body is read this way only on a line where
  it runs where a call the line spells runs it: a line that may also run a body some other way (a
  program the shell fills in, `eval` or `source`, a hook or a `trap`, a call before the
  definition or a name handed to a command, an exported or `GIT_` environment, a definition that
  may not stand, or a one-command body zsh reads past) is read as before, its bodies from a place
  the guard cannot name. A move after an assignment a substitution fills is followed, and
  `git branch -v` given a name counts as making that branch (part of #7056).
