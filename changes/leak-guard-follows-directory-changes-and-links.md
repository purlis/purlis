### Security

- The leak guard now reads a file a command opens from where the line has moved to. After a
  `cd`, `pushd` or `env -C` into the state folder, or a `git -C` there, a later read that a glob
  or an expansion completes into a vault is refused, in a subshell or a substitution too. Where
  the line moves somewhere it cannot know (a directory held in a variable, `cd -`, `popd`), a
  later read that would name a vault from the state folder is refused; other reads pass. A call
  that already stands inside the state folder reads its relative paths from there.
- A link (`ln`, `ln -s`, `link`) to a vault or another secret in the state folder is refused, so a
  later read through it cannot open the vault without naming it. Links made earlier, or by
  another program, are left to the sandbox, which denies a vault by its real path.
- An expansion deeper below the state folder is read as a folder only the shell knows: on a line
  that spells a `..`, a read through it is refused, since the value may climb back to the vaults.
