### Fixed

- **The guards read these lines as a shell does.** Some command lines are now read the way a
  shell runs them where they were read differently before. A line that names git and runs a
  program held in a variable may be refused where it was not; naming the program outright
  avoids that.
