# Amended 2026-12-27 (§5): held names are matched by Unicode case folding

*For #10736. Follows the amendment of the same day on the names mise reads.*

**Why.** The Mac's file system compares names by Unicode's case folding, in one canonical form. The
rules that hold a name matched each ASCII letter in both its cases and no other character. So a name
the disk takes for a held one, such as `.vſcode` for `.vscode`, was matched by no rule until it was
on disk.

1. **There is one fold.** `crate::casefold::folded` says what the disk takes for one name, and its
   tests ask a real disk where the volume folds case. Every pattern that holds a name is now written
   from it: `s` matches `s`, `S` and `ſ`, `k` the Kelvin sign too, and `ss`, `st`, `ff`, `fi`, `fl`,
   `ffi` and `ffl` their ligatures and `ß`. Letters past ASCII in a held path match in either case,
   with an accent written whole or apart. The dotless `ı` stays another letter, as on the disk. One
   kind is not matched: a letter with two accents or more, with them in another order than Unicode's
   canonical one.
2. **Seatbelt and the Linux wrap read the same patterns**, so the rule is the same on both. On Linux,
   whose disks mostly do not fold case, a name spelled so is refused too, as `.GIT` already was.
3. **Claude Code's own sandbox on a Mac takes globs**, which have no alternation, and macOS reads a
   glob's class by bytes. So each character past ASCII that may stand in a held name is a glob of its
   own, with `*` where another may follow. Each part of a held path is held so by itself, in any
   folder: written after each whole path, these globs took a chat's rules from 372 KB to 1,232 KB,
   past the 768 KB a chat may have with a read-here folder. They hold a little more than the name,
   but only names with such a character. For a held path, only what is below its deepest existing
   folder is spelled out: the sandbox names a folder on disk as it is there.
4. **What purlis compares itself uses the same fold**: the sentence for a refusal, the look at what
   arrived in a chat's folder, the files a moved branch may run, a write purlis makes for a chat, and
   the check of what a chat's commit stages. One check stays exact: that no chat could have written a
   file, which a run handed a vault's value rests on.
5. **`mise.lock` is held**, with `mise.<environment>.lock` and both names with a leading dot. mise
   installs a tool by the address and the checksum the lock file gives, so one a chat wrote could
   choose what the person's own mise runs. A chat already cannot write the `mise.toml` it belongs to.
   The names with an environment or a leading dot are believed to be read, not confirmed.
