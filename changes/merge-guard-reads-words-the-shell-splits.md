### Security

- The merge guard now reads a command the way the shell will split its words. A value the same
  line sets to a literal is read as those words, so `x='gh pr merge 5'; $x` is a merge and
  `CMD="cargo test"; $CMD` is not. A value it can't read (a substitution, `read`, a decoded
  `$'…'`, a name the shell sets itself, such as `PWD` after a `cd`) is treated as a merge where
  the shell splits it into a program or a wrapper's words. It also reads a word inside another
  expansion (`${nosuch:-$x}`), zsh's splitting forms (`$=x`), a blank carved out of any value
  (`gh${IFS}pr`, `gh${PS4#?}pr`), and an unquoted heredoc handed to a shell (#7750, #7751).
- A shell whose script comes from stdin, a process substitution or a file the same line writes
  is now treated as a possible merge unless the guard can read that script: `echo 'ls' | bash`
  and a quoted heredoc are read, while `curl … | bash` or `base64 -d | bash` is held (#8595).
