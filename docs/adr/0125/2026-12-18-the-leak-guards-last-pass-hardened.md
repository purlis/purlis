# Amendment 2026-12-18: the leak guard's last pass, hardened

Amends [ADR 0125](../0125-blocks-are-off-by-default-and-opt-in-per-family.md) and its
[amendment of 2026-12-16](2026-12-16-the-leak-guard-reads-one-more-form.md), for the leak guard
alone. The person's ruling of 2026-12-16 on #9753: *close the class*.

## The decision

The last pass reads more of what reaches a program, on a line near the state folder:

- **A name the shell puts together.** The line counts as near where it holds a dot, alone or
  with the first letters of the state folder's name, and the rest of the name right after an
  expansion, a brace's close or a `+=`; and where a dot and letters end at a brace's comma or
  close.
- **What carries a name.** A variable holds the state folder or a secret path where an
  assignment, a value added with `+=`, a default that assigns (`${name:=…}`), `printf -v` or
  `read` gives it one. Where any word of the line names one, the last word (`$_`) and the
  positional parameters may carry it too.
- **Names handed on.** A listing's names are handed on unless every program it is piped to is
  a plain filter (`head`, `sort`, `grep`, `wc` and their like, named as themselves, writing no
  file and told to read no list of files; `sed` and `awk` only with a script that can open or
  run nothing). A listing written to a file is handed on too. The list is of what only filters,
  so a program nobody has thought of takes the names.
- **A script `awk` or `sed` runs.** They keep their reading as readers, but a script that names
  the state folder or a secret path is refused where it can run a command or open a file: an
  `awk` script that runs, reads or writes, a `sed` script that is not substitutions alone.
- **The environment.** A value in front of a program, or one the line exports, is a word handed
  to it. Programs that take a path by its name, and purlis, keep their own reading.
- **Words that join paths.** A word holding `:`, `=` or `,` is read in its pieces too, each with
  its dot segments taken out as one path's are.
- **`find`.** A wildcard in a test's value is read as a pattern only where `find` reads the test
  as one: not where a word in front takes the test's name as its value, nor after a word whose
  value the grammar does not know.

And one ordinary line runs again: a dot and one bracket expression (`.[dev]`) is a dot and one
character, never the state folder.

## The cost

More ordinary lines near the state folder are refused: a listing of it written to a file or
piped to a program that is not a plain filter, a value naming it in front of a program or
exported, and an `awk` script that names it and can run or open anything. Each refusal says
how to go on: leave the folder out, or ask the person to run it in their own terminal.

## What stays the sandbox's

As before: a path the line never spells, and text a program builds and runs itself. A name put
together by a program's own formatting (`printf` joining pieces) is text a program builds.
