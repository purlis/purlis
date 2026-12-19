### Security

- **A `#` that the shell reads as part of a word no longer hides the rest of the line from the
  guards.** Every reader of a command line now decides where a comment starts by one rule, the
  shell's own, so a merge, a branch move or a credential command later on such a line is refused
  wherever it is refused written plainly (#9791, #9806).
