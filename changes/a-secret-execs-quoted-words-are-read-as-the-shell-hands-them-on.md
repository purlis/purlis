### Security

- **A heredoc's reading of a `purlis secret exec` line reads its verb and its `--` as the shell
  hands them on.** The shell takes the quotes off a word before the CLI sees it, so a quoted
  or escaped spelling of `secret`, `exec`, `persona` or `--` reaches the CLI as the bare word.
  The reading that decides whether a command runs the text a heredoc hands it compared those
  words as written, and so could read the command as the wrong word. It now reads them as the
  shell does.
