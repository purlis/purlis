### Security

- **The guards read a parameter expansion's default the way bash expands it.** A file the
  default, assignment or alternate word of a `${…}` names (`cat ${x:-.charter}/vaults/f.json`)
  is now opened as far as the leak guard is concerned, in every spelling the line can give it,
  nested and quoted ones included; a word with too many such spellings to read is refused as too
  big to check. And a `${…}` whose word spans lines is read across them, as bash, dash and zsh
  read it, so a `#` line inside it no longer hides a quote, and with it the merge, vault read,
  dispatch or `--no-verify` written after it, from any guard (#7752, #7849).
