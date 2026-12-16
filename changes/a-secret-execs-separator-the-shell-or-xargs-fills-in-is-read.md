### Security

- **The guards read the command behind a `purlis secret exec` whose `--` the shell or `xargs`
  supplies.** A `secret exec` with no `--` on its line can still get one from the input
  `xargs` or `parallel` hands it, or from a word the shell fills in. Before this change the
  guards read the command after the wrong word in both cases. Now such an `xargs` line is held
  as unread, and a word that may become the `--` is read both ways, also where the verb is
  quoted, where the word is a glob, inside a script handed to a shell or a quoted
  substitution, and by the merge hold. A word that may expand to nothing in front of the
  command is taken off, as it is behind `nice`.
