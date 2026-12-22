### Security

- **The leak guard's last pass reads more of what reaches a program.** Near the state folder it
  now reads a name the shell puts together or spells from values the line sets, a name a
  variable, the last word or a positional parameter carries, a command substitution kept as
  text in a value or a subscript, a listing handed on to anything
  but a plain filter given plain words (through a group, a subshell or a loop too) or written to
  a file a later command reads, an `awk` or `sed` script that can run or open something, a
  reader's option that runs a program, and a value in the environment. A `find` wildcard counts
  as a test's pattern only where `find` reads the test, and `pip install .[dev]` and a line
  added to an ignore file run. Some ordinary lines near the state folder are refused that ran
  before; each refusal says how to go on (ADR 0125, amended 2026-12-18; #9753).
