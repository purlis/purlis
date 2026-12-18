# Amendment 2026-12-16: the leak guard reads one more form

Amends [ADR 0125](../0125-blocks-are-off-by-default-and-opt-in-per-family.md) and its
[amendment of 2026-12-03](2026-12-03-an-allowlist-near-a-vault.md), for the leak guard alone.
The person's ruling of 2026-12-16 on #8627: *close it, although it refuses some ordinary lines*.

## The decision

Behind the readers, forge CLIs and links it already reads, the leak arm reads the words of
**every other program** as paths it may open, on a line that spells the state folder's name (or
a dot segment the shell may complete into it), or from a call that stands inside it. From inside it, a word the shell completes counts where
the line can spell it. A secret
path, or the state folder itself, among them is refused. The refusal says to use `secret exec`,
or to leave the state folder out.

`gh`, `glab` and purlis keep their own readings. An exemption is by the program's own name, so
it does not hold for a program named from another folder or on a line that defines a function
or an alias, nor for a list of names handed on to a program that may open them.

A short list of exceptions takes a path by its name alone (`ls`, `stat`, `test`, `echo`,
`mkdir`, `chmod`, `rm` and their like). `find` is read where it runs a program on what it finds,
`git` by its subcommand, with messages and search patterns left out, and an `--exclude` value
is a path left out rather than opened.

The list is of what is exempt, so a program nobody has thought of is read, not passed.

## The cost

Some ordinary lines are refused that ran before: a command that moves, writes or packs a vault
file or the whole state folder for a reason of its own, and a command that names one only in
prose it is handed. The person runs those in their own terminal, or the chat leaves the folder
out.

## Two follow-ups from #9061

- A relative read refused because the guard no longer knows where the shell stands says that,
  and no longer says that the line reads a vault file.
- `eval` of what `ssh-agent`, `fnm env` or `brew shellenv` prints leaves the place known. Only
  those, named bare or from the folder it is installed in, with flags alone, as the first
  commands of the line.

## What stays the sandbox's

A path the line never spells, and text a program builds and runs itself.
