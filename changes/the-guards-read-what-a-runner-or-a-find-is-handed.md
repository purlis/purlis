### Security

- **The guards read the command a package runner, a `find`, an `xargs` script or a versioned shell
  is handed.** A git write or another guarded command behind one of these is now refused wherever
  the same command written plainly is, and so is a line whose braces depend on a shell option or a
  variable the guards cannot see. A branch folder's one-writer rule counts such a git as a writer
  too, and a git that only reads when it is told to write a file (#10768).
