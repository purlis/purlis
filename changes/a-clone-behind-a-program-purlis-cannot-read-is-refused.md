### Security

- A sandboxed chat's `git clone` run through a program purlis cannot read before the shell
  runs it (a variable, or a function the line defines, which may be git or a command that
  runs the words after it) is refused, with how to spell it out, unless its source is a URL
  or it writes no working tree. A clone sent to a folder only the shell names is checked
  where its source is a full path, and refused where the source is named from that folder.
  More of the ways a runner and git's options can be spelled are read as the shells and git
  read them.
