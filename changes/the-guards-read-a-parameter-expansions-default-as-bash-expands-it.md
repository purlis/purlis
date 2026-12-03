### Security

- **The guards read a parameter expansion's default the way bash expands it.** A file the
  default, assignment, alternate or replacement word of a `${…}` names
  (`cat ${x:-.charter}/vaults/f.json`, `cat ${HOME/*/.charter}/vaults/f.json`,
  `cd ${x:-.charter} && cat vaults/f.json`) is now opened as far as the leak guard is concerned,
  in every spelling the line can give it, nested and quoted ones included, with a `$name`, `$@`
  or `$(…)` beside it read as empty. A path opened through a `${…}` form purlis does not read
  (zsh's flags and nested forms) is refused, and so is a word with too many spellings to read.
  Every guard also reads the line with each default taken, so a program, verb or flag a default
  writes (`${x:-git} commit --no-verify`) is seen. And a `${…}` whose word spans lines is read
  across them, as bash, dash and zsh read it, so a `#` line inside it no longer hides a quote,
  and with it the merge, vault read, dispatch or `--no-verify` written after it, from any guard;
  where such a `${…}` holds a substitution and its end cannot be read for certain, the call is
  refused (#7752, #7849).
