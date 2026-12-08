### Security

- **A git write inside a double-quoted command substitution is held as the unquoted one is.**
  Quotes around a substitution change only how its output is split, and the commands inside it
  still run. The guards on the project's root, its own git folder and a branch folder now read
  such a substitution's commands at any depth, as an argument or an assignment's value.
