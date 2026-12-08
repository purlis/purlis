### Fixed

- **The guards read the command that opens a `case` arm.** The shell reads a `case` pattern up
  to its `)`, and the arm's first command starts right after it. The command reader every guard
  shares took the pattern for part of that command, so its program was read as the pattern; it
  now reads `case WORD in`, each pattern and each arm as the shell does, also inside a
  substitution, a shell's string or `eval`'s words (#9267).
