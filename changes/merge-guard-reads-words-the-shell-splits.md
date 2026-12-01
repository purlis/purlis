### Security

- The merge guard now treats a command as a merge when the shell would split its words where
  the guard can't see them. This covers a word joined through `$IFS` (`gh${IFS}pr${IFS}merge`)
  and a program filled in from a value the same line sets, such as `x="$(echo …)"; $x`, a
  variable split at an `IFS` the line sets, or an array or positional parameter run as the
  program. A program filled in from the environment (`$EDITOR notes.md`) is read as before
  (#7750, #7751).
