### Security

- **A command the shell builds is refused where purlis can't tell a text's lines apart.** In a
  command whose quotes don't balance and that mixes a heredoc with a comment, or ends a line in
  backslashes, purlis now reads the lines in order, as a shell does. Where it still can't tell where
  each line starts, it refuses, with prompts off, a text whose words the shell builds from a brace
  expansion, a wildcard, a function's arguments or `xargs`. It already refused one that named a
  merge or a release, and now reads a filled-in command there behind a prefix such as `timeout 5` or
  a quoted option value. The guard on the project's branch refuses a command it can't read when the
  shell may build `git` in it. A string handed to `su -c` is read as one handed to `bash -c` is
  (#10036, #10226).
