### Fixed

- A sandboxed chat's `git clone` is checked, not refused, where the line has just set the
  variable that names its program in the command right before, where git is wrapped in a
  function that only hands its words to git, or where its source is a home-folder path in a
  folder only the shell names. The word `clone` after another program named by a variable is
  left alone. Where purlis still cannot read the program, its advice now says what to do when
  that program is not git. A clone whose command word only the shell fills in, on a line that
  spells `clone`, or whose program purlis cannot read and whose source may be a folder here
  though it reads like a remote, is refused as unread.
