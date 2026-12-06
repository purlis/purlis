### Fixed

- **The plane-root guard reads what is fed to a shell from the heredoc layout.** A heredoc body
  the layout feeds a shell is read as that shell's script, however the line around it splits
  into commands, and a line the guard cannot split (a quote never closed, a trailing backslash)
  is refused where it may name git. The layout finds where a substitution closes past later
  lines between a body and its close, a quote spanning them included, and past the bodies of
  later heredocs inside the same substitution. The release floor refuses, unattended, a script
  a quoted heredoc feeds a shell that it cannot read.
