### Security

- **More spellings of a command the shell builds are refused where purlis can't tell a text's lines
  apart.** In a command whose quotes don't balance, the guard on the project's branch now finds a
  `git` the shell builds behind a quoted value with a blank in it, a line continuation, `time -p`, a
  compound command that opens later on the line, or zsh's glob parentheses. With prompts off, a
  merge or a release whose word is matched by zsh's glob parentheses, or split by a line
  continuation, is refused there too, and so is a script another program pipes to a shell (#10548).
