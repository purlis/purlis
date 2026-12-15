### Security

- **zsh's flagged expansion standing as the program is read whole**, behind any wrapper that
  runs its words (`nice`, `timeout`, `xargs`, `sudo` and the like): a line is refused where any
  word of that command names a writer in any part or holds an expansion or a substitution, so
  flags holding a brace, a subscript holding an expansion, a substitution glued to the default
  or a splitting flag over the whole command no longer hide a git. Such an expansion that
  `find -exec` or `ssh` only hands `echo` or `printf` as an argument is let through again
  (#9623, part of #7056).
