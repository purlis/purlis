### Security

- **A stand-in under the name of a program the merge guard trusts no longer hides a merge.** The
  guard trusts a few programs never to run their words (`cat`, `grep`, `git log`,
  `purlis worktree commit`), so a `gh` among those words is a file or a search word. It now trusts
  such a name only when it is written bare and found on `PATH`, or as the absolute path the bare
  name resolves to, on a line that changes no `PATH` and plants no program. A planted program
  includes a nested shell's startup file (`BASH_ENV`, `ENV`, `ZDOTDIR`, `--rcfile`), an exported
  function (`BASH_FUNC_…`), a `PATH` changed inside a `trap`, an `emulate -c` or a `${PATH:=…}`,
  and a name the shell fills in (`export $v=…`). A `trap`'s string is read as the script it runs.
  A function or an alias the line defines under a trusted name, a wrapper such as `env` or
  `nohup`, or the shell's handler of a name not found, is held where the line names a forge CLI
  or fills in a word, and one whose name the shell fills in is always held.
