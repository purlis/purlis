### Security

- A chat's command whose `${…}` or `$(…)` purlis cannot read to its end (a `case` inside
  `$(…)`, or `${…}` nested too deep) is now refused with its own reason, so it cannot hide a
  `git commit --no-verify`, a merge or a vault read written by a default after it. The guards also
  read a quote inside a double-quoted `${…}`, a `cd` directory, a function body and a
  `--body-file=` value the way the shell does, and a long line of `$` words is checked in time.
