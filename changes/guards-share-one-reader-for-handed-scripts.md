### Fixed

- **Every guard reads a script handed to a shell the same way.** The guards that read a script a
  command line hands a shell now share one reader. It covers the ways a shell can be handed a
  script beyond a `-c` string, including a shell named anywhere among another program's words,
  and the guards read each script from the folder it runs in. A script handed on in a folder the
  shell fills in is refused only when it holds a git that writes, not whenever it mentions git.
  A script handed on deeper than purlis reads now gets its own explanation, instead of one about
  an unclosed quote. What an interpreter, a remote machine or a container runs is still out of
  scope (#9254).
