# Amendment 2026-12-18: the leak guard's last pass, hardened

Amends [ADR 0125](../0125-blocks-are-off-by-default-and-opt-in-per-family.md) and its
[amendment of 2026-12-16](2026-12-16-the-leak-guard-reads-one-more-form.md), for the leak guard
alone. The person's ruling of 2026-12-16 on #9753: *close the class*.

## The decision

The last pass reads more of what reaches a program, on a line near the state folder:

- **A name the shell puts together.** The line counts as near where it holds a dot, alone or
  with the first letters of the state folder's name, and the rest of the name right after an
  expansion, a brace's close or a `+=`; where a dot and letters end at a brace's comma or
  close; where its words, spelt with the values the line sets (the positionals `set --` gives
  too, and a plain replacement, trim, cut or change of case of one), name it; and where the line lets a glob match a
  dot folder and a glob stands before the rest of the name. Past the gate, a word is spelt the
  same way.
- **What carries a name.** A variable holds the state folder or a secret path where an
  assignment, a value added with `+=`, a default that assigns (`${name:=…}`), `printf -v` or
  `read` gives it one, an element of an array giving it to the array. Where any word of the
  line names one, the last word (`$_`) and every positional parameter may carry it too. A word
  written in single quotes only reads none of them, but where a shell runs it as text (`eval`,
  `trap`, `sh -c`); in double quotes or none, every one does. A command substitution naming
  the state folder or a secret path, kept as text where the shell does not run it, is refused
  in an array's subscript, and in a variable any other word reads, however the variable was set
  (an assignment in any builtin's words, an array, `+=`, `printf -v`, `read`, `mapfile`, or a
  name or nameref set to such a variable's name): a builtin's own expansion may run it. Which
  substitutions the shell runs is read from the line, never from its quote characters; one it
  runs leaves its output, which is not text that runs.
- **Names handed on.** A listing's names are handed on unless every program it is piped to is
  a plain filter (`head`, `sort`, `grep`, `wc` and their like, named as themselves and run by
  nothing in front of them, writing no file, and given only the plain words their grammar
  knows: options and the values they take, and at most a pattern or a script, never a substitution or a value the line
  sets; `sed` and `awk` only with a script that can open or run nothing). A listing written to
  a file, through any descriptor, is handed on where a later command of the same text may open
  the file. What a group, a subshell or a loop hands on, each command in it hands on. A program
  that prints a name it is given hands it on as a listing does, and a listing with no path
  written is of where the shell stands, wherever the line moved it. The list is of what only
  filters, so a program nobody has thought of takes the names.
- **A script `awk` or `sed` runs.** They keep their reading as readers, but a script that names
  the state folder or a secret path is refused where it can run a command or open a file: an
  `awk` that runs, reads or writes, read over all its words; a `sed` script that does more than
  substitute, print, delete or move lines in memory, however it is handed. A reader's option
  value that holds a blank is read in its words, and a reader `xargs` runs with a replace string
  is read as any program is.
- **The environment.** A value in front of a program, spelt with the values the line sets, or
  one the line exports (`export`, `set -a`, the all-export option by any of its names), is a
  word handed to it. Programs that take a path by its name, and purlis, keep their own reading.
- **Words that join paths.** A word holding `:`, `=` or `,` is read in its pieces too, each with
  its dot segments taken out as one path's are.
- **`find`.** A wildcard in a test's value is read as a pattern only where `find` reads the test
  as one: not where a word in front takes the test's name as its value, nor after a word whose
  value the grammar does not know.

And one ordinary line runs again: a dot and one bracket expression (`.[dev]`) is a dot and one
character, never the state folder.

## The cost

More ordinary lines near the state folder are refused: a listing of it written to a file that
a later command reads, or piped to a program that is not a plain filter or that is given more
than plain words, a value naming it in front of a program or exported, an `awk` that names it
and can run or open anything, a substitution naming it kept as text, and a filter given an
option it does not know, such as one that runs a program. A listing written to
a file with nothing after it to read the file, such as a line added to `.gitignore`, runs.
Each refusal says how to go on: leave the folder out, or ask the person to run it in their own
terminal.

## What stays the sandbox's

As before: a path the line never spells, and text a program builds and runs itself. A name a
program puts together itself is text a program builds.
