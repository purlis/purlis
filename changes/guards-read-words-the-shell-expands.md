### Security

- **The git and credential guards read a command's words as the shell expands them.** A brace
  expansion in a git subcommand, the program's name, or an ssh host, user or URL, and a git
  subcommand that `xargs` fills in from its input, are now refused wherever the command written
  plainly is. Turning a repository's auto-merge on with `gh repo edit` is held for an unattended
  chat, as the same setting through the API already was (#10225).
