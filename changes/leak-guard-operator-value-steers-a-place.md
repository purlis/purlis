### Fixed

- The leak guard no longer refuses an ordinary read on a line that only prints a value made
  from `$HOME` or `$PWD` through an operator (`${PWD##*/}`), exports a search path from one, moves
  by one inside a subshell that reads nothing before it closes, or copies a file from one to a
  name nothing on the line reads. Such a value still leaves the folder unknown where a move that
  outlives its subshell, a read, a walk, or a copy or link a later word reaches may take it, and
  where it sets a variable the shell moves by in any spelling, or reaches a later interpreter
  through its environment, a file or a pipe. A
  long run of assignments from such values is now read in linear time.
