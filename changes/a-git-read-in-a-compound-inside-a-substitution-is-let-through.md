### Fixed

- **A git read held in a loop or a `case` inside a command substitution is let through.** An
  assignment whose value was such a substitution was refused by the plane-root branch guard as a
  command it could not read, though it moved no branch. Where every git on the line only reads,
  a segment that only assigns now runs no program of its own, and the commands of its
  substitution are judged as their own; a line with a git that may write is read as before. A read
  in a function's body is read as before only where it is strictly a read; a command that
  defines a function whose body may write is refused whole (part of #7056).
