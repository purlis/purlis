### Security

- The guards find the program behind more of the words that can stand in front of it. They now
  see through an empty expansion inside a double-quoted substitution
  (`echo "$($a cat <vault>)"`) and through a replacement (`${a/x/y} cat <vault>`). They see
  through a wrapper named by its path or not listed before (`/usr/bin/env`, `timeout 5`,
  `stdbuf -o0`, `time -p`, `xargs`, zsh's `noglob`), and through a redirection written with
  `>&`, `>|` or a descriptor (`2>/dev/null cat <vault>`, `{fd}>x cat <vault>`). zsh's `$=a`,
  `$a[1]` and `${=a}` are read too, as are an array assignment (`a[0]=1 cat <vault>`,
  `x=( 1 2 ) cat <vault>`) and a brace expansion that makes the command
  (`{cat,<vault>}`). Each of these let a vault read, a forbidden flag or a merge through.
