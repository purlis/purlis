### Fixed

- **`purlis secret exec` with no command after it is no longer refused as a guard crash.** The
  release floor crashed reading such a line, so the guard refused it as `guard-crashed`. The
  floor now reads it like any other line and leaves it to fail on its own.

### Security

- **The guards read the command `purlis secret exec` runs when no `--` comes before it.** The
  CLI runs the first word after the vault that is none of its options, `--` or not, but the
  guards read such a command only after a `--`, so a git write or a merge behind it went
  unread. They now read it as the CLI does: with no `--` on the line, the first such word; with
  one, whatever follows the first `--`, as before. A `secret exec` with no command behind
  `xargs` or `parallel`, which takes their input as its command, is held as `xargs env` is.
