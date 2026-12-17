### Security

- **zsh's flagged expansion is read wherever zsh may run it**, not only at a command's first
  one: after an array or a redirection in front, in an `always` block, made an array by
  `set -A`, behind a developer tool's runner, and where its flags or a pattern build the name.
  An array that splits a substitution into words is no longer let through as one that only
  lists lines. A default that runs on past a separator inside its braces is read to its end,
  with its braces closed where zsh closes them, not at a brace zsh reads as text, and with
  the quotes, escapes and comments before it read as zsh reads them. Where that reading
  meets text it does not model exactly (a line continuation, arithmetic, a here-document, a
  `#` that is not plainly a comment), it holds the braces open, so a line that also names a
  writer is refused rather than let through. An argument zsh may
  rewrite with a glob or a qualifier is read whole. A writer's name as a path part of an
  argument (a dot-directory, a log file's name) and a later command's own flagged expansion
  no longer make an ordinary line refused (#9649, part of #7056).
