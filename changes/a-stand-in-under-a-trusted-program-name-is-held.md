### Security

- **A stand-in under the name of a program the merge guard trusts no longer hides a merge.** The
  guard trusts a few programs never to run their words (`cat`, `grep`, `git log`,
  `purlis worktree commit`), so a `gh` among those words is a file or a search word. It now trusts
  such a name only when it is written bare and found on `PATH`, or as the absolute path the bare
  name resolves to, on a line that changes no `PATH` and plants no program. A planted program
  includes a nested shell's startup file (`BASH_ENV`, `ENV`, `ZDOTDIR`, `--rcfile`, or a `HOME`
  or `XDG_CONFIG_HOME` it finds them under), an exported function (`BASH_FUNC_…`), a `PATH`
  changed inside a `trap`, an `emulate -c` or a `${PATH:=…}`, a name the shell fills in
  (`export $v=…`), any arithmetic (`(( ))`, `$(( ))`, `$[ ]`, `[[ x -eq 0 ]]`, a subscript or an
  offset that is not a number), and zsh's `::=` and flag groups (`${(P)v}`). A `trap`'s string is read as the script it runs.
  A function or an alias the line defines under a trusted name, a wrapper such as `env` or
  `nohup`, or the shell's handler of a name not found, is held where the line names a forge CLI
  or fills in a word, and one whose name the shell fills in is always held. No list of names and
  shapes can be complete: the guard stops accidents and the common routes, not every spelling a
  shell accepts.
