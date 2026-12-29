### Security

- **The guards read a command's words past its redirections, and more of what `xargs` and braces
  make of a line.** The shell takes a redirection out of a command's words wherever it stands, so
  a git write with one before its subcommand is now refused wherever the same write without it
  is. So is a command `xargs` fills in with every word of its input at once, and a line with a
  brace that one shell reads differently from another (#10319, #10377).
