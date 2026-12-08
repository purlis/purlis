### Fixed

- **A sandboxed chat is told why a git write in a shell string would fail.** The project and
  branch git guards, which explain a write to the project's own git folder or to a branch
  folder's record, now read a script handed to a shell, whether by a shell's `-c`, by `eval`, or
  by a runner such as `watch` that hands `sh -c` its words, as a line of their own, from where it
  runs. The sandbox already refused these writes; the chat now gets the guard's explanation
  first instead of a bare lock-file error (#9244).
