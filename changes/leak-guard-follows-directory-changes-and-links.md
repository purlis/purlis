### Security

- The leak guard now reads a file a command opens from where the line has moved to. After a
  `cd`, `pushd`, `chdir` or `env -C` into the state folder (a wrapper inside a wrapper's folder
  too), or a `git -C` there, a later read that a glob, a brace or an expansion completes into a
  vault is refused, in a subshell or a substitution too, and so is any read from a folder there
  that a glob or an expansion completes. `cd -`, `popd` and `pushd` go back to the places the
  line made; where a place was made before the line, a later read that would name a vault from
  the state folder, or from the folder written after the part the shell decides, is refused, and
  the places known stay where the shell may stand. A move one shell makes and another does not
  (`chdir`, which is zsh's alone, or a `cd`, `pushd` or `popd` option other than `-L` and `-P`,
  which one of them refuses or, as bash's `-n`, takes without moving) is read both ways: the
  shell may stand where it moved to or where it stood. Each shell keeps its own directory
  stack, so a `popd` after a stack turned one way in bash and another in zsh goes to the top of
  either, and a `popd` with a folder, which neither shell moves for, leaves the shell where it
  stood. A move behind `&&` or `||` runs, is skipped or is read both ways as the command before
  it answered in that shell, and a move in a subshell ends at its `)`. Everyday runs of moves
  that come back to where they started, such as `pushd -q app; …; popd -q`, are allowed
  however often they repeat. A call that already stands inside the state
  folder reads its relative paths from there, and `~-`, `$OLDPWD`, `~+` and `$PWD` from where
  the shell stood or stands, not from a wrapper's `-C`. A long run of moves is read in time
  proportional to the line. Moves back up from deep below a folder a glob or an expansion
  names land where the shell does, however the climbs are grouped, so that folder is still read
  as one that may be the state folder. Past a few dozen folders, the guard stops spelling out the start of
  the place, and reads a later word as it reads one from a folder it cannot know, or as one from
  the state folder where the folders it stopped spelling might lead there.
- The known cost of reading a folder that cannot be known: from there, a read whose first
  folder is the whole name of a secret entry of the state folder, such as `browser/README.md`
  or `vaults/README.md`, is refused, because that folder may be the state folder.
- A link (`ln`, `ln -s`, `link`) to a vault, another secret or the state folder itself is refused,
  so a later read through it cannot open the vault without naming it. Links made earlier, or by
  another program, are left to the sandbox, which denies a vault by its real path.
- An expansion or a brace deeper below the state folder is read as a folder only the shell
  knows: on a line that spells a `..` path segment, a read through it is refused, since the
  value may climb back to the vaults.
