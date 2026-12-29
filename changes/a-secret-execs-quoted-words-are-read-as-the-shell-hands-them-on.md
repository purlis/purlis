### Security

- **A heredoc's reading of a command reads its quoted words as the shell hands them on.** The
  shell takes the quotes off a word before a program sees it, so a quoted or escaped spelling of
  `purlis secret exec`'s verb, its `--` or one of its options, or of a wrapper's option, reaches
  the program as the bare word. The reading that decides whether a command runs the text a
  heredoc hands it compared those words as written, and so could take another word for the
  command that runs. It now reads them as the shell does.
