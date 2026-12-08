### Security

- **A git write inside a double-quoted command substitution is held as the unquoted one is.**
  Quotes around a substitution change only how its output is split, and the commands inside it
  still run. The guards on the project's root, its own git folder and a branch folder now read
  such a substitution's commands at any depth, as an argument or an assignment's value. A
  command whose program a substitution prints, where that substitution names git, is refused as
  one the guards cannot read, since what it runs is known only when the shell runs it.
