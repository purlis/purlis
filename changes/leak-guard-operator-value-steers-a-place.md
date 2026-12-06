### Fixed

- The leak guard no longer refuses an ordinary read on a line that only prints a value made
  from `$HOME` or `$PWD` through an operator (`${PWD##*/}`), exports a search path from one, moves
  by one inside a subshell that reads nothing before it closes, copies a file from one to a name
  nothing on the line reads, or lists names under one with a `find` that prints to the terminal.
  Such a value still leaves the folder unknown where a move that outlives its subshell, a read, a
  walk, or a copy or link a later word reaches may take it, where it sets a variable the shell
  moves by in any spelling (zsh's flag groups included), or where it reaches a later interpreter
  through its environment, a file or a pipe (`awk` and `sed` with an inline script included), by
  a name however many assignments away, one a builtin sets (`printf -v`, `read`, `mapfile`), or
  one the shell computes at an `export`. A long run of assignments from such values is now read
  in linear time.
