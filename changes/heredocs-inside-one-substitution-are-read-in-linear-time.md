### Fixed

- **A long command with many heredocs inside one substitution is read in time proportional to
  its length** (#8970). This includes a substitution left unclosed and a chain of inner
  substitutions, each closed and another opened. The guards step past the later heredocs'
  bodies as the shell does, where they had read them as commands again for each heredoc. Such a
  command is no longer refused for running out of the hook's time. Where those bodies would
  make GNU bash 3.2 end the substitution elsewhere, each place is still read. Where reading
  them all would cost more than a few times the command's length, the command is refused at
  once as too big to check, rather than after the hook's time runs out.
