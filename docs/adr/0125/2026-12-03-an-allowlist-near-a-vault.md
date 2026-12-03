# Amendment 2026-12-03: an allowlist near a vault

Amends [ADR 0125](../0125-blocks-are-off-by-default-and-opt-in-per-family.md) for the two arms
it leaves ungated, the leak guard and the commit guard's hook skip. Read beside
[ADR 0041](../0041-a-plugin-is-a-subprocess-or-charter-has-no-plugins.md), which keeps every guard
in-process, and [ADR 0124](../0124-who-judges-a-chat-and-how-much.md), whose amendment of
2026-11-23 makes the merge guard a shell text layer behind the sandbox. Design of record: the
steward's leak-guard oracle design v3 and its round-3 review (2026-12-03); the person's rulings of
2026-12-03: *refuse what the scanner can't read with confidence near a vault, and don't imitate
shell corners*, and *disclosure is private only*.

## Where purlis was

The leak arm and the hook-skip arm read a line through a reader per form a word can take. Behind
them, since #8738, a fail-closed rule refused a line that named a vault path or a hook skip and
ran a program, or a word in front of it, that was not plain text. Seven rounds of review
(#8757 to #8799) each found one more form the readers passed and a real shell ran, and each
round added a reader. A denylist of forms has no end.

## The decision

### Two tiers

**Tier 1, the allowlist** (`plainlead::allowlist`). A line a tier-1 trigger fires on is refused
unless the whole of it is in one grammar: plain ASCII words, single quotes holding no `$` or
backquote, double quotes holding no `$`, backquote or backslash, `;` `&&` `||`, redirections
`>` `>>` `<` to a word and `>&N` `<&N`, assignments of plain values in front of the program,
and the quoted commit-message heredoc `"$(cat <<'ID'` … `ID` alone on its line … `)"` as the
word right after `git commit … -m` and nowhere else (anywhere else it is a substitution). Its
program word is no reserved word, no builtin that runs text or changes parsing, no attribute
setter and no zsh precommand modifier (`-`, `noglob`, `nocorrect`, `builtin`, `command`,
`exec`); no word, or the part of one after its first `=`, is a shell, `eval` or `source` by its
folded basename; no assignment in front names `PATH`, `IFS`, `ENV`, `BASH_ENV` or the other
variables that change how the shell reads; a redirection's target, folded and with `..` taken
off lexically, names no vault path; on a `git … commit` line no word or target names a hooks
directory. A line that passes is still judged by the leak and commit arms.

**The triggers** are text predicates on the line folded (default-ignorables dropped, NFKC,
lower case, NFKC) with its quotes ignored, blind to separators. Each is also read on the line
with every commit-message heredoc's body in its place, so a body hides none, and git's words are
read twice, split blind and split as the shell splits, so a quoted value of a global option that
holds a blank, `;` or `,` hides no subcommand. Each run of git's words is walked once, so the
triggers take time in proportion to the line:

| Trigger | Fires on |
| --- | --- |
| `vault-path` | a vault path written out or hidden (`naming()` is Literal or Hidden), or a state folder's name and a guarded name anywhere after it |
| `commit-hook-skip` | a git word anywhere (basename `git` or `git.exe`, after a `/`, a backslash or quotes), git's global options, the subcommand `commit`, and after it an `-n` cluster or `--no-v…`; or git's own binary `git-commit` (`libexec/git-core/git-commit`), which the commit arm also reads as `git commit` |
| `no-verify` | `-no-v` anywhere |
| `hooks-directory` | a `git … commit` line naming `.git/…/hooks`, `.husky` or `hooksPath` |
| `git-config` | `git -c` (or `--config-env`) of `alias.*`, `core.hooksPath` or an include, or a key hidden behind what the shell decides; `git config` with such a key; an assignment of `GIT_CONFIG_PARAMETERS`, `GIT_CONFIG_COUNT` or `GIT_CONFIG_KEY_*` |

**The hook-skip verdict** (#8821 round 3) comes before the grammar, for the commit guard. Three
rounds of review each found a hook skip that every reader passed: an abbreviated `--no-verify`,
a global option taking a value that no reader knew, an unquoted substitution as an option's
value, a program that runs its arguments, an empty quoted word, and git's config (an include, an
alias). So the trigger is the verdict: a line is refused, with no reading of its grammar, when
its folded words, quotes taken out and split blind, hold in order, all on one physical line of
the command as written (a backslash-newline joins two)

- a git word (basename `git`, `git.exe` or `git-commit`, read with a backslash as a `/` too),
  later the word `commit`, and later an `-n` cluster or `--no-v` and anything after it
  (`hook-skip`); or
- a git word, later `-c`, `--config-env` or `config`, then a key `core.hooksPath`, `include.*` or
  `includeIf.*` (`config-moves-hooks`), or an `alias.` key whose text holds `commit` and, later,
  an `-n` cluster or `--no-v…` (`alias-skips-hooks`).

A command split across physical lines is left to round 2's trigger and the grammar, and the
grammar refuses a newline inside quotes (`newline-in-quote`) on a line where a git word has a
word holding `commit` after it, so a quoted newline cannot carry a skip off the line the verdict
reads. A commit-message heredoc's body is not spliced into the verdict's line: it is a message
only as `git commit -m`'s value, and anywhere else the grammar refuses it. The same walk marks
a line with a git word and a later `commit` on one physical line as a commit line for the
hooks-directory check. git's words are also read a third way, as the shell splits them with an
empty quoted word kept and a `$(…)` inside a word kept whole, beside the two readings before it.
`--shallow-file` and `--attr-source` take a value in every reading of git's global options.

**Tier 2** is the rule before it, unchanged, on its own broader triggers (a bare `vaults`, `-n`
anywhere on a line with `commit`). It runs behind tier 1 on every line tier 1 lets through, so
no line it refused before is let through now; its readers stop growing. A finding tier 1 misses
moves its trigger into tier 1, unless this record puts it out of scope.

**The refusal** names the construct, its 1-based character position and the trigger, says to
put the command in a script file (Write) and run it, and keeps the
`purlis secret exec --env NAME=<key> -- <cmd>` way out. Each construct has a tally key (`dollar`,
`backquote`, `backslash`, `pipe`, `background`, `paren`, `brace`, `glob`, `tilde`, `bang`,
`comment`, `newline`, `control`, `non-ascii`, `heredoc`, `unclosed-quote`,
`dollar-in-single-quote`, `double-quote-not-simple`, `redirection`, `redirection-to-vault`,
`assignment-quoted`, `append-assignment`, `special-assignment`, `zsh-equals`,
`refused-program`, `shell-or-eval-word`, `hook-directory`, `idiom-malformed`,
`newline-in-quote`, and `empty-command` for a separator with no command before it; and the
verdicts `hook-skip`, `config-moves-hooks` and `alias-skips-hooks`). The commit guard tallies its
refusal under the key; the leak guard's tally prefix holds the key and the trigger and never
the position.

### What counts as a bypass

- **A bypass** is a line the guard allows that a shell under test reads, exposes or hook-skips,
  where the line itself names the guarded path or the hook skip. It is fixed, with a corpus row.
- **The ceiling**, counted and never fixed by a reader: a program handed text it runs itself.
  Shells, `git -c alias.x='!…'` and `git config alias`, `env -S`, `watch`, interpreters
  (`python3 -c`, `perl -e`, `node -e`), `awk` (`getline <`), `sed` (`r`, `e`), `make -f`, pagers
  and `man` through `LESSOPEN`. The grammar refuses the shells and `eval` and the alias config;
  the sandbox denies the rest their reads.
- **Out of scope (#8742), never a reason to widen tier 1:** a `cd` into the state folder, a path
  a variable builds, a line naming only a bare `vaults`. They stay with tier 2 and the sandbox.

### A known pre-commit gap

`git cherry-pick`, `git revert`, `git merge`, `git rebase` and `git am` make commits without
running the pre-commit hook, with no flag at all. They are no trigger of tier 1: their plain
forms skip the hook as surely as any other, so holding them to the grammar would refuse only
their pipes and heredocs, which skip no hook (an arm for them, measured, refused 165 lines more
for no gain, and was taken out). That is accepted, not a bypass: the content
comes from commits that already exist, pushed content is still scanned by CI's secret scan, and
the nightly oracle's `skip` verdict reports such a commit as evidence.

### Disclosure

A bypass line found later is disclosed privately only: never in a public issue, which may say
only that the nightly was not clean.

## What it costs

Measured with the real Rust (the `#[ignore]` replay in `plainlead::allowlist`'s tests, which
prints counts only) over the 166,490 distinct Bash commands of the person's local transcripts
outside guard work, on 2026-12-03. "Today" is the readers and tier 2, the guard before this
change.

| First trigger that fired | Near | Refused | Newly refused |
| --- | --- | --- | --- |
| `vault-path` | 381 | 323 | 297 |
| `commit-hook-skip` | 41 | 40 | 33 |
| `no-verify` | 77 | 66 | 60 |
| `hooks-directory` | 10 | 10 | 9 |
| `git-config` | 28 | 26 | 19 |
| **All** | **537** | **465 (0.28 %, 1 in 358)** | **418 (0.25 %)** |

Of the 537, the guard before this change refused 50. Of the 418 newly refused, 333 are scripts
(multi-line, or one line over 400 characters), whose way out is a file. The largest costs are a
heredoc (200), a pipe (72) and a `$` (61).

**The hook-skip verdict (round 3)**, replayed over 167,057 distinct commands outside guard work
(the same transcripts, a day later), against round 2 (#8821) on the same list: refused 481 →
503, so 22 newly refused, none let through that round 2 refused. By kind: `hook-skip` 17
(one-line chains that search for `commit` as text and later use `-n`), `newline-in-quote` 2,
`double-quote-not-simple` 2 and `heredoc` 1. Read across the whole command instead of one
physical line, the verdict refused 157: scripts that name git and `commit` and, lines later, a
`head -n`.

The design's Python estimate was 755 near and 684 refused, with an arm for the other commands
that make commits; its vault rows (381 near, 323 refused) match the Rust exactly. That arm,
built and measured here, refused 165 lines more (632 refused, 583 newly), almost all a merge's
pipe, a heredoc or a `$`, none of which skips a hook, and was taken out.

## Consequences

- The readers of #8757 to #8799 stay as tier 2's scan and stop growing.
- A command near a vault that the grammar refuses is written into a script file and run, or
  split so that the part naming the vault is plain.
- Rolling back is one revert of a pure-Rust change: a two-way door.
