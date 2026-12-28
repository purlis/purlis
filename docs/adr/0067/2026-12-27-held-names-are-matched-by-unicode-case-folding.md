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
   glob's class by bytes. So a spelling with a character past ASCII is a glob of its own. Four rules
   keep them exact and few:
   - **Each is a whole held name, in the folders its plain rule holds it in**, and has no `*` the name
     does not. The first form held each part of a path by itself, in any folder. In the merge queue's
     macOS run of 2026-12-28 a chat was then refused plain names, as if `ſ` in a rule were `s`:
     `/**/purliſ`, from the path of a held file, shut every folder called `purlis`. A test now
     reads each such glob with plain letters and requires a rule the chat already has.
   - **None is written for `ſ` or the Kelvin sign.** By that run a rule with `ſ` is the plain rule
     again, so it can hold nothing more. The ligatures and `ß` have a glob each.
   - **Only names from purlis's own lists have them**: later code, a project's vaults, and at the
     floor its state folder, its manifests and purlis's sockets. A name has at most 15. Each is a
     Read or Edit rule and not in the sandbox's own lists too, since Claude Code holds a command to
     those rules as well.
   - **A chat's whole set of rules is capped by a test**, in paths and in bytes. Claude Code hands its
     sandbox every path in one argument, and macOS holds a command line to 1 MiB. The run above had
     5,026 paths and started no command.

   **What this leaves, for Claude Code on a Mac.** That macOS reads a name with `ſ` or the Kelvin sign
   as it reads the rule is inferred, not seen: `tools/seatbelt-case.sh` asks a real chat in the merge
   queue. A path held as a whole path, and a name in a folder a person granted, have no glob for a
   ligature. A held path that is not there yet and has letters past ASCII of its own is still written
   out, in at most 128 spellings. Seatbelt and the Linux wrap, which take a pattern, hold every one
   of these.
4. **What purlis compares itself uses the same fold**: the sentence for a refusal, the look at what
   arrived in a chat's folder, the files a moved branch may run, a write purlis makes for a chat, and
   the check of what a chat's commit stages. One check stays exact: that no chat could have written a
   file, which a run handed a vault's value rests on.
5. **`mise.lock` is held**, with `mise.<environment>.lock` and both names with a leading dot. mise
   installs a tool by the address and the checksum the lock file gives, so one a chat wrote could
   choose what the person's own mise runs. A chat already cannot write the `mise.toml` it belongs to.
   The names with an environment or a leading dot are believed to be read, not confirmed.
