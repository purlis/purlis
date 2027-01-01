# Recorded corpora

Real harness output, recorded off a pseudo-terminal, for benchmarks (spec §Limits, research
§9.3) and for tests that need output no synthetic generator would think of.

| File | What it is |
| --- | --- |
| `claude-code-session.raw` | Claude Code 2.1.274 answering "Print the numbers 1 to 2000, one per line", on a 150×42 terminal, macOS 26.2, 2026-09-17. 132 KB, ending mid-session where the recorder hung up. |
| `shellseg-oracle.jsonl` | Command lines the Python charter's `hooks.py` docstrings name as bypasses that SHIPPED (529 rows), each with what the frozen Python answers for every function of the shell reader, the heredoc layout, the wrapper split, the leak guard, A2, A4, A5/A6 and A7. Every filesystem answer in it is a path **relative to the fixture plane the replay builds**, never an absolute one, so the file is the same on every machine; the probe INPUTS ride along in the `pr` key, so the replay tests hold no copy of the recorder's tables. |
| `shellseg-generated.jsonl.gz` | The same answers for 2,399 command lines out of the retired fuzz's 200,000 seeded cases, chosen as described below. Same row shape. 17.7 MB as JSON Lines, 1.84 MB gzipped. |
| `planeroot-oracle.jsonl` | Every command line A3's and A3b's docstrings name as a bypass that shipped, and every defect filed from their port (202 rows): `{case, request, answer}`, where `request` carries every probe the recorder derived and every path is written against `@B@`, the fixture's base directory. |
| `planeroot-generated.jsonl.gz` | The same for 1,710 of the retired fuzz's 50,000 seeded cases, each recorded WITH the git layer on. 3.5 MB as JSON Lines, 0.32 MB gzipped. |
| `fold-to-ascii.txt` | Every code point whose fold, as the leak guard folds a line (`plainlead::fold`: default-ignorables dropped, NFKC, lower case, NFKC), holds an ASCII letter, `.`, `/` or `-`, with what it folds to. Generated once by `tools/ucd/fold-to-ascii.py` from Python 3.14's `unicodedata` (Unicode 16.0) and `tools/ucd/16.0.0`, with four later code points the script names; `plainlead::allowlist`'s tests fold every code point and compare. |
| `planeroot-fixture.json` | The git-repository fixture both plane-root corpora were answered against, as steps; the replay builds it again from these. |

## The oracle corpora are frozen

The four `shellseg-*` and `planeroot-*` corpora were recorded **once, on 2026-09-23, from the
Python charter pinned at 50d31dc** (`diazoxide/charter-plane`), by the differential harnesses that
used to live in `tests/differential/` (`shellseg.py`, `planeroot.py`). Those harnesses are
retired: charter-app is standalone, and nothing in its code or CI installs or asks the Python
charter any more. The recordings are the app's contract from that day on. They are replayed with
no Python present by `crates/charter-core/tests/the_shell_is_read_the_way_python_reads_it.rs`,
`…/the_leak_guard_answers_what_the_python_answers.rs`,
`…/the_golden_rule_and_the_prose_guards_answer_what_the_python_answers.rs`,
`…/the_handoff_guard_answers_what_the_python_answers.rs` and
`…/the_plane_root_guards_answer_what_the_python_answers.rs`; a failure names the row as
`file:line` (1-based, of the decompressed file for a `.gz`).

**How the generated subsets were chosen.** The recorder generated exactly the cases the fuzz
generated (`shellseg.py`: 200,000 from seed 20260920, 199,471 of them generated; `planeroot.py`:
50,000 from seed 20260922, 49,798 generated) and measured, for every generated case, the
branches the harness's own `reached()` reports — 47 guard branches for the shell reader, 43
branch names for the plane-root guards. For the shell reader it also measured the reader's
vocabulary, which `reached()` does not: every bare operator token the lexer produced, the one a
line ends on, the lexer's error, and which per-line predicates answered true (57 features). It
then took a greedy k-cover — repeatedly the case covering the most still-under-covered features,
until every feature the full run reached was reached by min(20, n) chosen cases (min(5, n) for a
reader-vocabulary feature) — and added a fixed seeded random sample on top (seed 20260923: 2,000
shell cases, 1,500 plane-root cases), dropping duplicates. Every branch and feature the full run
reached, the subset reaches. The files are gzip with a zero timestamp, so re-recording wrote them
byte for byte the same.

**One chosen case was taken out again**, because its answer belongs to the machine and not to
the guard: `sudo --chdir=/tmp grep --recursive TOKEN --exclude-dir='[b-a]' .` walks `/tmp`, and
whether that walk contains the fixture plane's `vaults` depends on where the machine keeps its
temporary directories. On macOS that is `/var/folders/…`, so the recording answered "allowed".
On Linux it is `/tmp`, so the replay refused. The live differential ran both sides on one machine
and never saw it. Replaying the corpora on Linux and on macOS shows every other row answering
the same on both.

The vocabulary features exist because the branch cover alone was measured to be too coarse: a
`pipeline_continues` that forgot `|&` survived a subset chosen on guard branches, while the full
run reached a trailing `|&` 65 times. With the features, the replay fails on it.

**Changing an answer.** There is no oracle to ask any more, so an answer changes only on
purpose: edit the row (for a `.gz`, decompress, edit, and recompress with
`gzip -9n`), and say in the pull request which row, what it said, what it says now, and why the
app now disagrees with the Python it was ported from. Rows are never regenerated wholesale.

**Answers changed on purpose so far.** #345, #346 and #347 fixed guard bypasses the frozen
Python had, so the rows that recorded its allow now record the refusal. In the plane-root rows:
a `cd` not joined by `&&` (after `;`, `||`, `&`, a newline, or in a pipeline or subshell), a `cd`
whose destination the guard cannot name (`$VAR`, a glob, `cd -`) or reads as the shell does (`~`,
a logical `..`), a wrapper's chdir flag, a `git` in capitals or split by quotes (`g''it`), an
inline alias used in a different case, a re-cased root, and a working directory inside the root's
repository. In the prose-guard rows: a `gh`, `glab` or `charter` in capitals. The re-cased rows
were recorded on a filesystem that folds case; on one that does not, the replay links
`@B@/PLANE` to the root so the recorded answer holds on both. The keys that moved are the verdicts (`bra`,
`rst`, `fsh`, `csh`) and what the walk found on the way (`prg`, `rga`, `cb`, `gt`).

**And in the shell-reader corpora (#348, #350, #351):**

- The release floor (`rfr`): a `git tag` read clears only its own segment (#348).
- The leak guard (`lr` and `gseg`): an `rg` glob without `!` is an inclusion (#350), and a
  script or pattern read with `-f`/`--file` is a file operand (#351). With those, the leak guard
  reads the options of `grep`, `rg`, `ag`, `sed` and `awk` the way getopt does: values after
  `=`, in clusters and after long-name prefixes; `--` ending the options; and the other flags
  that take a value.

**And in the plane-root rows, the root guards reading a line as a whole:** a `git reset` in any
mode that takes commits no upstream has off the root's branch (`--soft` and `--mixed` too) is
refused; a `git reset` or `git checkout` after an earlier command on the line that may change the
repository is judged as unknown where nothing is measured at risk; a git command word the shell
fills in, and an unquoted command substitution among git's own options, are refused. The keys that
moved are `rst` and `bra`.

**And one answer that moved with no row to edit (#1515): asking for the handoff command's
help.** The Python's A7 refused every handoff that no quoted heredoc feeds, `charter handoff
--help` among them. The app's guard lets that one through, because the program prints its help
and reads no brief: only where `--help` or `-h` is the bare word right after `handoff`,
nothing is fed to the command, and the call holds no other handoff. Neither corpus holds a
handoff with a help flag, so no recorded answer changed, and a new row cannot be written by
hand: a row carries every reader's answer under the recorder's own probes. The divergence is
held instead by a table in `the_handoff_guard_answers_what_the_python_answers.rs`
(`asking_for_help_is_the_one_answer_that_moved_from_the_pythons_and_only_where_it_is_help`):
each help spelling with the Python's answer and the app's, and each shape that only looks
like a help ask, which is still answered as the Python answers it. That test fails if the
recording ever gains such a row, so the row is then answered where the others are.

**And where the shell reader learned more of bash's quoting.** The frozen Python read words with
`shlex`, which knows neither ANSI-C quoting (`$'…'`) nor bash's `$"…"`, and which keeps a
backslash-newline as part of the next word. The reader now reads all three as bash does, so
169 shell-reader rows record what the shell makes of those lines (`shellseg-oracle.jsonl` rows
42, 45, 46, 81, 102, 170, 410, 411, 418, 496, 501 and 502, and 157 generated rows). Every one of
them holds a `$'…'`, a backslash-newline, or (one row) `${` before a blank; none changed from
refused to allowed. The keys that moved are the reader's own (`lex`, `sp`, `seg`, `so`, `sec`,
`gg`, `lp`, `che`, `cms`, `ghb`, `rr`, `ee`, `dac`, `a7seg`, `hs7`, `gseg`, `s4seg`), the heredoc
readings that follow from them (`hh`, `hcr`, `bh`, `hsp`, `dqs`, `hb`, `hsub`), and the verdicts
of the leak guard and A7 (`lr`, `ih`, `hl7`, `hr`, `hrd`, `ssh7`), each now a refusal where the
Python allowed.

**And where the prose guard's `report` rows stopped calling the command planned (#363).**
`charter report` exists now, so the `report bug` and `report gap` rows' destination no longer
ends in "(`charter report` is not in this version yet)". It reads "a report draft, which
`charter report` files as a PUBLIC issue on charter's own tracker". The wording is the only
change: 107 `shellseg-oracle.jsonl` rows and 472 generated rows hold it, in the table rotation
(`tbl`) and in the A6 answers that quote it (`csh`, `cpc`). No verdict moved.

**And where a heredoc has one reading (#359).** The frozen Python found heredoc openers with a
pattern (`_HEREDOC_RE`) that knew only a delimiter spelled as one identifier in one pair of
quotes, and ended bodies with bash's header reading; the two disagreed on some lines. The
openers now come from the header reading alone, so `ho` records each opener as
`[start, [delim, expands, dash, end]]` instead of the pattern's match. That shape change is the
only change on 100 rows of `shellseg-oracle.jsonl` and 403 generated rows. The other rows moved
because the header reading sees `<<''`, `<<""`, `<<'A B'`, `<<EO'F'`, `<<\EOF` and `<<$'…'` as
the heredocs they are, and no heredoc inside a here-string's `<<<`:
`shellseg-oracle.jsonl` rows 84, 85, 86, 88, 89, 93, 98 and 403 to 407, and 227 generated rows.
Those keys are the openers and what is asked of each (`how`, `op`, `ps`, `hcr`), the header at
a `<<` (`hh`), the strip plan and layout (`hsp`, `bh`, `hl`, `srh`, `gseg`, `lacr`), and A5's
body walk (`hb`), where an expanding body no longer ends on a line spliced onto the one before
it. No leak-guard (`lr`), A5 or A6 verdict moved. A7 (`hr`, `hrd`, `hl7`) moved on 16 generated
rows:

- rows 957, 1356, 1640, 1740 and 1747 now refuse where the Python allowed, and rows 95, 793,
  1111 and 1968 refuse for the shell-string reason instead of the brief-source one. Each opens a
  heredoc inside a `$( … )` that closes on the same line. GNU bash 3.2.57 runs the lines after
  it as commands, and so does zsh 5.9 on all of them but row 1356; the `charter handoff` among
  them ran. GNU bash 5.2.15 and 5.3 read those lines as the body instead.
- rows 453, 1593, 1787 and 1822 still refuse, for the brief-source reason instead of the
  shell-string one. They hold only a here-string `<<<EOF`, in which the Python's pattern saw a
  heredoc, so the lines after them are commands.
- rows 177, 1606 and 2007 now allow what the Python refused. Their `charter handoff` line is
  inside the body of a `<<""` or `<<EO'F'` heredoc that runs to the end of the input, and it ran
  in none of GNU bash 3.2.57, 5.2.15 and 5.3 and zsh 5.9. The Python refused it only because
  its pattern did not see that heredoc. Rows 177 and 1606 are still refused by the leak guard.

**And where the live-substitution walk reads process substitution.** The frozen Python's walk
(`_live_substitution`) looked only for `` ` `` and `$(`, so it answered "nothing live" for a line
whose only substitution is a process substitution, which the shell runs all the same. The walk
now reads `<(` and `>(` wherever they stand unquoted, and zsh's `=(` wherever zsh runs it, so
27 rows record the spelling the walk now finds in the `ls` key instead of `null`:
`shellseg-oracle.jsonl` rows 33 and 34, and generated rows 72, 125, 181, 232, 256, 272, 419,
426, 428, 480, 490, 575, 697, 787, 819, 995, 1016, 1176, 1335, 1403, 1928, 2002, 2038, 2116 and
2294.
`ls` is the only key that moved: no A5, A6 or A7 answer changed on any row, because none of
those lines is a prose command the guards judge.

**And where a heredoc inside a substitution is read with that substitution's command (#488,
#780).** The frozen Python skipped every quoted character when it looked for the command that
opens a `<<`, and the `$(` of a substitution inside `"…"` is quoted. So it read the opener of
`x="$(cat <<'EOF'` as the word `x="$(cat`, and of `echo "$(sh -s <<'EOF'` as `echo`. It also let
the `)` that closes an inner `"$( … )"` take back the start an outer `(`, `{` or `$(` had saved.
The opener reading (`how`) now starts at the program inside the substitution on 45 rows, and the
program it names (`op`) moved with it on 36 of them: `shellseg-oracle.jsonl` rows 55, 106, 107
and 447, and generated rows 171, 270, 331, 399, 472, 483, 520, 560, 595, 636, 690, 802, 846,
876, 1102, 1174, 1181, 1222, 1235, 1239, 1297, 1315, 1359, 1372, 1435, 1523, 1633, 1744, 1747,
1772, 1782, 1823, 1910, 2152, 2155, 2157, 2163, 2223, 2231, 2302 and 2398.

The command the substitution stands in is asked too, because it receives the heredoc's text:
a shell or interpreter, a remote shell, `source` or `.`, a program nobody can name, or the
substitution standing where the program goes runs the body. That moved `hcr` from "nothing
runs this body" to "a shell may run it" on 41 generated rows, the 40 below and row 2157 above,
and on rows 531, 644 and 1112 the layout (`hl`) and the leak guard's visible lines (`lacr`)
with it, each a backtick substitution in the program's place: generated rows 95, 152, 173,
203, 242, 357, 416, 462, 466, 516, 517, 531, 567, 644, 658, 784, 872, 911, 912, 957, 1049,
1112, 1251, 1353, 1356, 1357, 1572, 1731, 1732, 1740, 1743, 1791, 1807, 1851, 1872, 1968, 2088,
2235, 2291 and 2327. Every one of those answers moved toward refusing. No verdict of the leak
guard, A5, A6 or A7 (`lr`, `hr`, `hrd`, `hl7`, `csh`, `fsh`) moved on any row.

**And where the release floor refuses more ways an unattended run could merge (#866).** A forge
API call that is not a read, and whose endpoint or flags charter cannot read off the command
line, is now refused unattended, because charter cannot tell whether it merges. A call with a
body and no endpoint is one of them, since a later CLI could read its words differently. Fourteen
rows are such calls, so their `rfr` moved from `null` to that refusal: `shellseg-oracle.jsonl`
rows 246 to 252 and 256, and generated rows 1061, 1451, 2119, 2202, 2387 and 2389. `rfr` is the
only key that moved, and the attended answer (`rfa`) did not.

**And where an alias chain longer than the guard follows is refused (#1354).** The fixture's
`d1` reaches `checkout` in five hops (`d1` → `d2` → `d3` → `d4` → `d5` → `checkout`), one more
than the four the guard follows. The frozen Python stopped at `d5` and allowed the command. A
chain that is still on an alias when the hops run out is now refused, because its unseen end
may move HEAD. Sixteen rows run `d1` where the root is reached, so their `bra` moved from
`null` to that refusal: `planeroot-oracle.jsonl` row 117, and generated rows 143, 237, 443, 692,
749, 902, 908, 988, 1149, 1256, 1262, 1335, 1539, 1574 and 1616. Generated row 923 already
refused a later `git checkout feature`; it now refuses at `d1` first, with the new sentence.
`bra` is the only key that moved. `rga` still records where the four hops end.

**And where the leak guard reads a substitution however it is quoted (#1412).** The frozen
Python read a command substitution inside double quotes as part of one quoted word, so the
command inside was never asked about, and its docstring listed that as a limit. The leak guard
now reads every substitution a shell runs as a command of its own. Curated row 29 (a vault read
inside `"$( … )"`) moved from allowed to the read refusal. Generated rows 802 and 2302 moved the
same way: inside `"$( … )"` each runs a reader moved into the vault folder (`env -C`), which the
guard refuses there as it refuses the same command unquoted. `lr` is the only key that moved. `tests/it/a_substitution_is_read_wherever_the_shell_runs_it.rs` checks the new
reading against bash and zsh.

**And where a handoff became a dispatch (#1444).** The frozen Python's A7 kept the harness's
permission prompt in front of a handoff: it refused an unattended run, and every spelling the
host's `ask` rule did not match. Consent to a handoff is the dispatch grant now, which the app
asks the person for, so those two arms are gone and every sentence that named the prompt was
rewritten. Two keys moved, `hr` and `hrd`, on rows that hold a handoff, and no reader's key
did:

- `a7tbl` did **not** move, on any row. It still holds what the Python recorded: a count of
  its five sentences, two of them, and four tables. The replay reads the tables and no longer
  the count or the sentences, which the guard does not say any more; `hrd` pins the sentences
  it does say, on every row that refuses.
- `hr` on the 293 rows that hold a handoff (45 curated, 248 generated): the two callers with
  `bypassPermissions` are answered as the attended caller is, where they were answered
  `handoff-unattended`.
- `hr` and `hrd` on the 111 rows that were refused as `handoff-spelling` (curated rows 124 and
  493 to 504 but 501, and 99 generated rows). 40 are now allowed: each is a handoff the guard
  reads word for word (`python3 -m`, a path, a `VAR=` prefix or a wrapper, a quoted or escaped
  word, two spaces, a line continuation, **or a handoff inside a group `{ …; }`**, which was
  a spelling refusal and is newly read through, as a subshell and a loop body are) with a
  quoted heredoc. 45 are now refused as
  `handoff-brief-source`, which the spelling refusal used to answer first. 26 are still
  `handoff-spelling`, with its new sentence: a glob, an expansion or a no-break space where a
  word should be, or a handoff inside a backtick substitution.
- `hrd` on the other refused rows: the same reason, in the rewritten sentence.

Every row but the 111 was moved by rule from its recorded answer and then compared with what
the guard answers. The 111 took the guard's answer: the 40 and the 26 were read one by one,
and the 45 by the source each one names.

**And where a harness's own sub-agent is called a helper (#1525).** purlis's word for a
harness's sub-agent is "helper" now, so the shell-string refusal tells "a helper's handoff",
not "a helper sub-agent's handoff", from the chat's own. That phrase is the only change, made
by a script that replaced it and nothing else, in `hrd` alone, on the 110 rows that are refused
for that reason: `shellseg-oracle.jsonl` rows 87, 100, 103, 105, 173, 505 to 509 and 511 to
513, and 97 generated rows. No verdict moved.

**And where a `cd` not joined by `&&` is answered with how to join it (#1326).** A `cd` followed
by `;`, `||`, `&` or a newline still leaves the directory the line started in in play (#345),
and agents read that refusal as "the guard ignores `cd`". A branch or reset refusal that names
the root, on a line where such a `cd` (the shell's own, not redefined, not in a pipeline) comes
before the refused `git`, now says so and says to join the two with `&&`. The sentence is the
only change, and no verdict moved: `bra` gains it before the refusal's closing "The plane root is
one working tree…", and `rst` gains it at its end. 29 answers on 28 rows took it, inserted by a
script that changed nothing else on the line: `planeroot-oracle.jsonl` rows 183 and 184 (`bra`)
and 185 (`rst`); generated rows 31, 40, 204, 217, 225, 364, 374, 448, 602, 677, 1109, 1148,
1161, 1174, 1254, 1332, 1401, 1507, 1580 and 1611 (`bra`), and 352, 602, 871, 1003, 1310 and
1321 (`rst`). Which rows was decided by reading each line's segments as the walk does, since a
fixture with git repositories cannot be built where the edit was made; the replay checks every
row on CI.

**And the hint says what `&` does, and comes with an alias chain too deep to follow (#1093).**
A `cd` sent to the background by `&` never moves the shell at all, so the sentence now says that
apart from the `;`, `||` and newline case; all 29 answers above took the new wording, replaced
byte for byte. The refusal of an alias chain longer than purlis follows (`bra`, "past where
purlis follows them") gains the same hint, before its closing "The plane root is one working
tree…", where the same kind of `cd` comes before it: generated rows 443, 1149 and 1256. Chosen as
the rows above were, by reading each line's segments as the walk does; the replay checks every
row on CI.

**And where a checkout of `HEAD` with its paths out of sight names the restore that is allowed
(qw346).** `git checkout HEAD` with no path after a `--` on the line is refused, as the frozen
Python refused it: the paths a file or `xargs` hands git are out of the guard's sight, so
`HEAD` reads as a ref to move to. A chat repairing a half-updated root met "would switch to
'HEAD'" and stopped. The verdict is unchanged; the sentence now says it cannot be read as a
file restore and names the spelling that cannot move HEAD (`git restore --source=HEAD
--worktree -- <paths>`). One answer took it: generated row 836 (`bra`), whose alias `gco` runs
`checkout HEAD`. Generated row 327, a `switch` to `HEAD`, keeps its sentence: `git switch` has
no path form. The new sentence was checked byte for byte against what the guard says on a
repository where the edit was made; the replay checks every row on CI.

**And the spelling refusal names the handoff under both names (#1288).** The `hrd` answer of
a handoff whose words the shell rewrites (`handoff-spelling`) named only `purlis handoff`,
though it is met under either installed name. It now opens "`purlis handoff` (or `charter
handoff`, its older name) is refused" and says the rewrite is "in either name or in `handoff`"
where it said "in `purlis` or `handoff`". No verdict moved, and the sentence is the only
change, replaced byte for byte: `shellseg-oracle.jsonl` row 500, and generated rows 159, 625,
738, 750, 872, 912, 941, 1112, 1259, 1339, 1628, 1836, 1896, 1930, 2059, 2072, 2082, 2089,
2197, 2222, 2226, 2266, 2336, 2383 and 2390.

**And branch work goes to a branch folder first (#3798).** Every `bra` refusal ends with where
branch work belongs, and said "Branch work belongs in a workspace clone: `purlis workspace
create <task>`, then `purlis clone <repo>`." A chat that followed it made a second workspace
just to get a second checkout, which the app then refused. It now says "Branch work belongs in
a branch folder of the workspace's clone: `purlis worktree add <repo> <piece>`, then commit and
push from it with `purlis worktree commit` and `purlis worktree push`. A new task gets its own
workspace: `purlis workspace create <task>`, then `purlis clone <repo>`." No verdict moved, and
only that sentence changed, replaced byte for byte: 107 rows of `planeroot-oracle.jsonl`, 373
rows of `planeroot-generated.jsonl.gz`, and the `pretooluse-plane-root-branch` scenario of
`tests/fixtures/recorded/behaviour.jsonl`.

**And only a sandboxed chat commits through purlis (#3865).** The guard is asked of every
chat, and the #3798 sentence told each to commit with `purlis worktree commit`, which a chat
with no sandbox is refused ("use git"). "then commit and push from it with `purlis worktree
commit` and `purlis worktree push`." now reads "then commit and push from it: in a sandboxed
chat with `purlis worktree commit` and `purlis worktree push`, in any other chat with plain
`git commit` and `git push`." No verdict moved, and only that sentence changed, replaced byte
for byte in the same rows: 107 of `planeroot-oracle.jsonl`, 373 of
`planeroot-generated.jsonl.gz`, and the `pretooluse-plane-root-branch` scenario of
`tests/fixtures/recorded/behaviour.jsonl`.

**And every chat commits through purlis (#4534).** A chat with no sandbox now commits with
`purlis worktree commit` too, since a harness's own rules may refuse its plain git, so the
sentence goes back to the #3798 one: "then commit and push from it with `purlis worktree commit`
and `purlis worktree push`." No verdict moved, and only that sentence changed, replaced byte for
byte in the same rows of the same three files.

**And the floor's unreadable API call says what it could not read (#6294).** A `gh api` or
`glab api` call the release floor refuses as unreadable now names the part: the endpoint the
shell fills in and why the call is not a read (its method, a flag the floor does not know, or
its `-f`/`-F` fields), or an endpoint that climbs with `.` or `..`. It then says how to split
the call. The sentence the Python recorded still opens the answer, and the rest is appended to
it. No verdict moved. `rfr` is the only key that changed, on generated rows 1061, 1451, 2119,
2202 and 2389, each replaced with what the floor now says.

**And where the release floor reads a command the shell builds as one it cannot read (#7124,
#7131).** The frozen Python read a program or a charter noun as the text it was written as.
The floor now refuses, unattended, a line whose command the shell builds, because that command
could be a merge or a publish (Q331: this reading is the early warning, and the forge credential
is the lock, #7133). `rfr` is the only key that moved, from `null` to the floor's refusal, on
238 rows:

- **A charter noun the shell fills in** (#7124): a glob, a brace expansion, an expansion or a
  substitution where `handoff` or another noun goes, such as `charter hando?f`, `charter
  {handoff,}` and ``charter "a `env` b"``. Curated row 443, and generated rows 18, 52, 57, 69, 71, 78, 128, 159, 174, 280, 612, 617, 738, 853, 914, 988, 1088, 1168, 1200, 1226, 1355, 1394, 1407, 1574, 1594, 1614, 1736, 1765, 1788, 1819, 1880, 1896, 1903, 1930, 1931, 2072, 2082, 2111, 2166, 2226, 2233, 2297, 2310, 2328, 2340, 2370, 2383 and 2390.
- **A program the shell builds** (#7131): a command substitution anywhere in the program word
  that does more than print a path, whatever words follow (`x$(echo …)`, a line that is only
  `` `env` `` after a heredoc has ended, whose output the shell runs, and generated row 2125,
  whose backtick never closes), or a glob or a brace
  expansion there (`chart*`, `char?er`, `[c]harter`, and the fuzz's `?echo`). A substitution
  inside a heredoc body nothing runs is data, and is not read this way. Curated rows 35,
  455, 456, 469 and 470, and generated rows 22, 36, 38, 68, 77, 95, 106, 123, 152, 167, 173, 190, 203, 205, 224, 242, 255, 265, 327, 357, 391, 397, 402, 416, 436, 443, 444, 448, 462, 466, 472, 484, 493, 516, 517, 520, 531, 537, 559, 567, 584, 595, 620, 625, 638, 644, 658, 669, 697, 710, 715, 716, 717, 750, 780, 784, 793, 803, 812, 816, 818, 838, 846, 854, 861, 871, 872, 880, 893, 911, 912, 936, 938, 944, 957, 975, 989, 997, 998, 1049, 1056, 1111, 1112, 1175, 1178, 1181, 1184, 1189, 1195, 1222, 1251, 1255, 1259, 1262, 1291, 1293, 1329, 1330, 1339, 1353, 1356, 1357, 1372, 1381, 1392, 1402, 1408, 1411, 1435, 1456, 1469, 1495, 1528, 1532, 1572, 1598, 1610, 1620, 1628, 1630, 1637, 1660, 1684, 1692, 1729, 1731, 1732, 1740, 1743, 1744, 1747, 1753, 1754, 1785, 1791, 1792, 1797, 1807, 1812, 1822, 1824, 1836, 1847, 1849, 1851, 1865, 1872, 1902, 1914, 1924, 1939, 1968, 1973, 2016, 2018, 2027, 2037, 2039, 2043, 2059, 2067, 2088, 2089, 2092, 2114, 2121, 2150, 2158, 2208, 2216, 2222, 2231, 2232, 2235, 2238, 2289, 2291, 2312, 2313, 2327, 2335, 2339 and 2344.

Four rows this reading first moved went back to `null` in its second round (#7131): generated
rows 1052, 1263, 1283 and 1837, each a `python3 -m charter …` whose heredoc body holds
`` `env` ``. A body only an interpreter of another language runs is not shell, so a word at
the start of one of its lines is no program the shell builds.

Thirteen more went back to `null` in its third round (#7131): curated row 105 and generated
rows 529, 680, 736, 1154, 1305, 1316, 1412, 1550, 1583, 1874 and 2211, each a `$(which bash)`
or `` `which bash` `` program, and generated row 1713, whose program is a lone `?`. A
substitution whose body only prints a path (`which` of one name among them) makes a path, not a
command, and `?` alone matches only a name one character long, which no CLI the floor reads
has. Generated row 2125 moved from `null` to a refusal in the same round. And 161 rows this
reading had already moved kept their refusal with new words. In 158, a substitution in a
program word is now refused as one "that the shell splits into words, and it could print any
command", naming its body, where it was refused as a program "built by the shell". In three
(generated rows 617, 1614 and 1903, each a `bash <<'EOF'` whose body runs a charter noun the
shell fills in), the floor now reads `bash <<'EOF'` as a shell reading its script from stdin,
as every other guard reads it, so the noun is refused as a program built by the shell before it
is refused as a noun filled in. No verdict moved in those 161.

**And purlis's own prose on stdin is data (#8382).** The frozen Python took a quoted heredoc's
body as data only when it fed a reader (`cat` …), a `git commit -F -` or a `gh` body, so a
`charter report` or `charter dispatch` body was read as commands, and a report naming a vault
path beside an apostrophe was refused as a read of it. Those two commands keep or send their
stdin and run none of it, so their quoted body is now data on the same terms: quoted, and no
executor in its pipeline. Three keys moved, on generated rows 627, 1382 and 2093: `hl` (the
body's lines now dropped), `srh` (the text without them) and `gseg` (the segments of that
text, which no longer hold the dropped lines). In 627 and 1382 the body is `<<''`'s, an empty
quoted delimiter, so the two segments its `` a `env` b `` line made are gone. In 2093
(`<<'A' <<B`) only the quoted body A goes, as its `` `env` `` line and its `A` (three
segments): the second, unquoted body (`<<B`) still expands, and its `` `env` `` and `B`
stay segments, the same reading the guard already gives `cat <<'A' <<B`. No verdict moved.

**And a word in front of the program that the lexer cuts at a substitution places no program
(#8693 round 4).** The lexer cuts `env -C .charter$(true) cat vaults/f.json` and
`x=$(case …) cat <vault>` at the `$`, and the substitution's words follow in the segment, so the
word read as the program (`true`) is not the one that runs, and the frozen Python, like the
port, let the vault read through. Where an assignment or a wrapper's value ends at such a cut,
the leak guard now reads every word after it as a file the command may open, from the
directory a `-C` names. One key moved, `lr`, on generated rows 1112, 1550 and 2216, from `null`
to the read refusal: in each the cut is a substitution the line never closes (an escaped
closing backtick, or a `)` only inside a `# note`), a line no shell runs, and the words read
after it are a heredoc body naming a vault path.

**And a descriptor in front of its redirection is no program (#8724, #8723 round 2).** The
lexer gives the `2` of `2>/dev/null cat <vault>` (and the `{fd}` of `{fd}>x`) as a word of its
own, and the frozen Python, like the port, named it the program, so the vault read behind it
passed every guard. A number or a `{name}` in front of a redirection operator is now stepped
over with it. Three keys moved, `lp`, `sec` and `gseg`, on three rows, and `lr` on one.
Oracle row 156 (`2>/dev/null env cat .charter/vaults/x.json`) now names `cat`, the program the
shell runs, where it named `2`, and its `lr` moves from `null` to the read refusal: the vault
read the recording let through. Generated rows 1286 (`1<>…`) and 1712 (`1<<\|…`) name no
program where they named `1`: the rest of each segment is the redirection's target. No verdict
loosened.

**And a line that names a vault path runs only programs written plainly (#8738 round 3).**
Behind the readers of each form stands one rule (`purlis_core::plainlead`): where a line names
a vault path, every simple command's program, and every word in front of it, is plain text,
or the line is refused as unreadable, and a vault path built from unquoted braces or globs is
refused wherever it stands. One key moved, `lr`, from `null` to that refusal, on twenty rows.
In seventeen the program word is a substitution or a backquoted one, whose output the shell runs:
generated rows 38, 357, 529, 567, 957, 1255, 1305, 1316, 1807, 1923 and 2235 (`$( … )`,
`$(which bash)`, `${RUNNER}`), 516, 872, 989, 1411 and 1637 (a backquote), and oracle row 35
(`x$(echo .charter/vaults/x.json)`). Generated row 866 (`<&--file=…||<&=gitΣ`) has a
redirection target in front of its program that is not plain, and row 1857 a heredoc whose
quoted delimiter stands in front of the program. Oracle row 314
(`rg -g .charter/** TOKEN .`) is an unquoted glob that the shell expands into the files of the
state folder, the vaults among them, which `rg` then searches. No verdict loosened.

**And the same three rows' segment readings, which that change moved and did not re-record
(#8741 round 4).** The step over a redirection in front of the program also moved `s4seg`, the
credential guard's reading of each segment, on the three rows above. No verdict moved.
Oracle row 156 (`2>/dev/null env cat .charter/vaults/x.json`) now reads as oracle row 126
(`env cat .charter/vaults/x.json`) does: its first field is `.charter/vaults/x.json` where it
was `>`, and its URL arguments are that path alone. That field is the git subcommand, and it
means something only when the program is git. Generated row 1286
(`1<>@env𝟎""-EOF-Cxargs${charterx--reveal`) reads one segment with no program and no
arguments, `[null,false,false,false,false,[],null]`, where it read `<>`, because the `1<>`
takes the rest of the segment as its target. Generated row 1712 (`1<<\|& ୩$'é:}ø5(`) reads its
first segment the same way, for the same reason, where it read `<<`. Its second segment
(`["}",…,["}","ø5","("],null]`) did not move.

**And a line that ends open, or builds a vault path from a substitution, near a vault (#8741
round 4).** The plain-words backstop let a line through when its text ended inside a quote, a
substitution or a redirection, on the grounds that the shell runs none of it. That does not
hold: bash runs the lines before such a syntax error, and a reader that misreads a quote also
ends open where the shell does not. So such a line is now refused when it names a vault. The
backstop also counts a path as naming a vault when the shell decides what follows the state
folder's name. One key moved, `lr`, from `null` to the backstop's refusal, on 38 generated rows.
No verdict loosened. Four are whole lines whose vault path a substitution builds, so the shell
opens the vault file: rows 239, 1976, 2202 and 2389 (`gh api -F body=@ $(echo .charter)/vaults/x.json`,
`gh issue comment -n $(echo .char)ter/vaults/x.json`). The other 34 end open: rows 54, 146, 254,
257, 421, 438, 577, 624, 734, 813, 862, 937, 1061, 1152, 1165, 1227, 1272, 1366, 1511, 1646,
1684, 1705, 1719, 1950, 2129, 2137, 2150, 2260, 2318 and 2347 end inside a quote, a `$(` or
after a redirection operator with no target. Rows 483, 560, 1174 and 1197 end inside a `$(` or
a `(` whose `)` stands in a comment (`# note\ )`).

**And a heredoc opened in a `$(…)` that closes before its body (#8759).** The plain-words
backstop read the lines after `x=$(cat <<'A')` as the heredoc's body. bash 3.2 and zsh 5.9 do
not: the substitution ends with no body, and the next lines run as commands. So a heredoc
opened in a substitution must have its body inside it, or the line is unreadable, which is
refused near a vault. One key moved, `lr`, from `null` to the backstop's refusal, on thirteen
rows, each of that shape. Oracle row 98 (`x=$(cat <<'A')⏎.charter/vaults/x.json⏎A`) runs the
vault path as a command. So do generated rows 1823 and 2001 (`x=$( bash <<-EOF <<- 'EOF' > out
)⏎.charter/vaults/x.json⏎…`). Generated rows 500, 622, 876, 1102, 1104, 1239, 1555, 1633, 1640
and 2155 put a line naming a vault after such a substitution. No verdict loosened.

**And an allowlist near a vault (ADR 0125, amended 2026-12-03).** Where a line names a vault
path (written out, hidden, or split by a blank), the whole line must now be in one grammar of
plain words, simple quotes, `;` `&&` `||`, plain redirections and the quoted commit-message
heredoc, or it is refused, and the refusal names the construct, where it stands and why the line
was held. One key moved, `lr`, on 113 rows; `gseg` did not move, since the segment readers are
unchanged. No verdict loosened.

- From `null` to the allowlist's refusal, on 46 rows the readers let through: oracle rows 40, 62,
  71, 72, 73, 75, 80, 81, 92, 93, 96, 97, 122, 125, 161, 171, 172, 294, 296, 297 and 298, and
  generated rows 11, 156, 197, 205, 211, 212, 354, 404, 581, 785, 828, 1114, 1115, 1116, 1124,
  1190, 1223, 1249, 1341, 1386, 1609, 1745, 2048, 2218 and 2278. Most hold a heredoc other than
  the quoted commit-message one (26, its body data the readers already skipped); the rest a
  `(`, a brace, a backslash, a comment, a `$` or a character outside ASCII where the grammar
  reads none.
- From the plain-words backstop's refusal to the allowlist's, on 67 rows the backstop refused
  already: oracle rows 35, 98 and 314, and generated rows 38, 54, 146, 239, 254, 257, 357, 421,
  438, 483, 500, 516, 529, 560, 567, 577, 622, 734, 813, 862, 866, 872, 876, 937, 957, 989, 1061,
  1102, 1104, 1152, 1165, 1174, 1197, 1227, 1239, 1255, 1272, 1305, 1316, 1366, 1411, 1555, 1633,
  1637, 1640, 1646, 1684, 1719, 1807, 1823, 1857, 1923, 1950, 1976, 2001, 2129, 2137, 2150,
  2155, 2202, 2235, 2260, 2347 and 2389. The allowlist reads the line first, so its sentence
  replaces the backstop's. Four rows of #8741 round 4 (624, 1511, 1705, 2318) split the state
  folder's own name with a blank (`.char ter/vaults/x.json`), so no tier-1 trigger fires on
  them, and they keep the backstop's sentence.

**And a read from where the line, or the call, stands (#8742).** The leak guard reads a path a
command opens from the directory a `cd`, `pushd`, `env -C` or `git -C` moved to, and from the
call's own directory when that is inside the state folder; a word the shell completes there (a
glob or an expansion written outside single quotes) is read as one that may complete to a
secret. One key moved, `lr`, from `null` to the read refusal, on six generated rows, 77, 757, 939,
1372, 1752 and 1814. Each is recorded from the probe directory that is the state folder itself,
and each opens, from there, a word the shell completes (`gh release create "a $(env) b"`, an
asset named by `$'…'`, a `$(…)` handed to `tee`). The frozen Python never read a path against the
call's directory. No other key moved, and no verdict loosened.

Round 2 of #8742 (moves back kept, a second move below the state folder, nested wrapper
directories, braces, links to the state folder itself, a `..` read per path segment) moved no
recorded row: the mismatch list of `the_leak_guard_answers_what_the_python_answers` is the same
on the round's base and on the round. An earlier draft moved two rows' `lr`, a `cd` into a
substitution's output from the probe directory that is the state folder; a place that begins
with an expansion is now not read from the call's own directory, and both rows are back.

Round 4 of #8742 (a place below a glob or an expansion is kept normalised, climbing the plain
segments after the part the shell decides but never that part) moved no recorded row either:
the mismatch list is the same on round 3 and on round 4.

**And a line the plane-root guard cannot split into commands is refused where it may name git.**
The plane-root guard reads a line by the segments the shell reader splits it into, and the
frozen Python allowed a line the reader could not split: a quote never closed, or a trailing
backslash. Such a line is now refused where it may name git or holds a `$`, with a sentence of
its own (`cannot read this command: …`), since the guard has not read the `git` in it. A line
that does not lex only because of the body lines read as commands for bash 3.2's hedge is read
without them, and those lines as `heredoc::in_place_reading` reads them: a line ending in a
backslash joined to the next, each read as written and from inside a quote an earlier line may
leave open. It is refused for them only where one of them cannot be read and may name git. 171 rows' `bra` moved from
`null` to that refusal: `planeroot-oracle.jsonl` row 108, and 170 generated rows, from
row 16 to row 1710. `bra` is the only key that moved.

**And a line that runs `eval` leaves where the shell stands unknown (#8971 round 2).** A move
no follower can read (`eval`, a shell option that changes where `cd` lands, a named directory, a
`~` in braces, `$OLDPWD` through an operator, an assigned `PWD`) makes the arms refuse every
relative read on the line. One key moved, `lr`, on four generated rows, 989, 1305, 1408 and
1609. Each runs `… | while read l; do eval "$l"; done` over a heredoc, so the arms now refuse a
read the line opens (`.charter/vaults/x.json` as a word cut at a substitution, or `out.md`). The
frozen Python refused three of them with tier 1's sentence, which the arms' read refusal now
replaces, and allowed row 1408 (`tee out.md` in a substitution). No other key moved, and no
verdict loosened.

**And the sandboxed chat's two git guards refuse a line they cannot split into commands, where it
may name git.** The guard for git on the project's own repository and the guard for `git add`
and `git commit` in a branch folder now take the plane-root guard's rule: a line that does not
lex, even without the body lines read as commands for bash 3.2's hedge, is refused where it may
name git or holds a `$`. No recorded row moved, since no corpus here records either guard's
answer. Read over every command of the plane-root and shellseg corpora, from four folders, no
answer of either guard became weaker. 187 commands are newly refused, and none of them parses
in bash or zsh.

**And a line whose text is left open is refused where it may name git (#9253, #9265).** The
guards now read a command substitution in double quotes as a line of its own, so they scan the
text for where each one ends. Where the scanner finds a substitution, a quote, a heredoc body or
a `case` still open at the end of the text, what a shell would run of it is not known, and a
line that may name git is refused with a sentence of its own (`cannot tell where this
command's text ends: …`). One key moved, `bra`, on 23 generated rows: 256, 279, 291, 345, 351,
369, 412, 443, 449, 599, 645, 805, 836, 856, 890, 938, 1020, 1023, 1139, 1228, 1457, 1503 and
1598. Each names git and ends in a `$(` or a backtick that never closes. The frozen Python
allowed 15 of them and refused 8 with another sentence (a branch it would create, or a restore
or an alias it could not read), which the new sentence now replaces. No other key moved, and no
verdict loosened: the mismatch list of `the_recorded_plane_root_cases_answer_what_the_python_answered`
is otherwise the same on main and on the change.

**And the leak guard reads one more form (#8627, ADR 0125 amended 2026-12-16).** One key moved,
`lr`, from `null` to the new refusal, on oracle row 142 (`doas a-b=1 cat <vault file>`): the
row's program is the word after `doas`, which is no assignment, so what it is handed is
read. So did
generated rows 1074, 1490, 1671, 2130 and 2341 (`tee` and `git show` handed a protected path),
and rows 772, 1240, 1303 and 1335 (`python3 -m charter`, which is exempt only by its own name,
and two lines no shell would run), and rows 1081, 1259 and 1837 (`xargs` handed the state
folder, and two words the shell expands, read from a call inside it).
And a read refused for a place the guard lost, on a line that spells no protected path, now says
so (#9061): those among generated rows 1353 and 1408. No verdict loosened.

**And a `#` that goes on with a word begins no comment (#9791).** Where a comment starts is now
one rule, the shell's, that every reader asks. The frozen Python took a `#` for a comment wherever
a blank or an operator stood right before it; after a line continuation, which the shell takes
out, the word before the backslash goes on and the `#` is its text. One key moved, `ci` (where a
line's comment starts), on one generated row, 2064, from 21 to -1: no comment, so what follows the
`#` is read. No other key moved, and no verdict loosened.

**And a comment in a backtick's body ends with the body (#10224), read so beside the old reading
(#9844).** One key moved, `rfr`, from `null` to the floor's refusal, on generated rows 593 and 2068.
Each has a comment between two backticks, which hid the end of a body whose program is then one
the floor cannot read. No shell runs either line: its quotes do not balance. No verdict loosened.

**And the floor refuses, unattended, a text whose lines cannot be placed that hands a shell a script
from a pipe (#10548),** as it does in a text that lexes. One key moved, `rfr`, from `null` to the
floor's refusal, on one generated row, 1428: a program's output piped to `bash`, beside a heredoc and
a `#`, in a text whose last line ends in a backslash. No verdict loosened.

## The session recording

Re-record with:

```bash
python3 tools/record-corpus.py fixtures/corpora/claude-code-session.raw \
  "Print the numbers 1 to 2000, one per line, with no commentary. Do not stop early."
```

Run it in a neutral directory (`/private/tmp/…`), never inside a plane or a home directory:
the harness prints its working directory, and the recording is public.

**Check every new recording before committing it.** A harness prints whatever it was shown.
Grep for usernames, hostnames, tokens and e-mail addresses first.

**This recording contains no `?2026` synchronized-output blocks.** That version of Claude Code
did not use them for this answer, so the synthetic generator in `fake-harness` remains the way
that path is exercised.

For bigger loads, replay it repeatedly rather than recording a huge file:
`fake-harness --corpus fixtures/corpora/claude-code-session.raw --loops 16`.
