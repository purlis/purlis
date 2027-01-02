# The hooks

A hook is the harness calling purlis at a moment nobody had to remember: a session
starting, a prompt, a tool call about to run, a turn ending. Every one of them is a
`charter hook <name>` call. What the app itself runs for a hook is its own binary, by its
absolute path inside the app bundle (see [install.md](install.md)). A hook a plane declares in
its own `.claude/settings.json` as a bare `charter hook …` is found on the chat's `PATH`, which
the app extends with its bundle's directory.

The app ships a Claude Code plugin in its bundle and loads it into each chat it starts, with
`claude --plugin-dir`, so the hooks arrive with the chat and there is nothing to install per
project or per machine. Its hooks name the app's `purlis` through `$PURLIS_HOOK_BINARY`,
which the app sets in the chat's environment. The four guards before a tool runs
(`pretooluse`, `pretooluse-read`, `pretooluse-edit`, `pretooluse-dispatch`) are not in that
plugin: they ride on the chat's `--settings`, by the binary's path, beside the permission hook
(#7067). A Codex chat is armed with the state hooks, the
Bash guard and the block word after a command as `-c hooks.<Event>=…` flags. Both are for that session alone; see
[harnesses.md](harnesses.md#per-profile--armed-at-launch).

## What this version answers

`charter hook --list` prints every word the binary answers, with the event and tool matcher
each is wired to.

| Hook | What it does |
| --- | --- |
| `sessionstart`, `userpromptsubmit`, `notification`, `subagentstop`, `stop`, `sessionend` | reports what the session just did to the app that started it, which is how the window knows which chat needs you. Outside the app it has nobody to tell, except that `sessionstart` starts a background forge refresh |
| `userpromptexpansion` | Claude Code only: answers nothing, and tells the app which skill a `/<skill>` the person sent expanded into, by its `command_name`. A skill Use skill… typed into the chat starts its run on it; any other is not recorded (#2775) |
| `sessionstart`, in a plane | also briefs the session, as `additionalContext`: the workspace gate (confirm a workspace before repo work, unless the session is locked to one or `$PURLIS_WORKSPACE` pins it; a plane-root chat, `$PURLIS_PLANE_ROOT_SESSION=1`, is told it is at the root instead, and is shown every workspace as one it may manage in place of a workspace's todos and neighbours), the persona it was started as and a digest of that persona's memory, memory not yet shared, the workspace's oldest open todos, the plane's other workspaces, the piece the session stands in, and, in a chat the app started, where it is working: who asked for it, its sibling tasks and the other chats running as its persona (see [personas.md](personas.md)). It also freezes each persona's `tools:` for the persona tool gate below |
| `userpromptsubmit`, in a plane | also adds, as `additionalContext`, the commitment gate: a prompt that asks for work and leaves a real fork open (open-ended wording, a broad scope, something irreversible, a long many-part ask) is told to scout first, then ask the operator at the fork before building. Only on the first prompt of a harness session and on a later prompt that asks for a code change, one that opens with the ask itself ("please", "ok, now" or "can you" before it at most), so never on a short reply, the answer to a question or a design answer such as "agree at all, but …" (#1988). The first prompt is known from the gate's own record of the session, `commit-gate/<sid>`, keyed by the session id every harness that runs the hook hands it; a record the gate cannot write makes the prompt a later one. A chat resumed under the same session id is past its first prompt; one its harness resumes under a new session id has its next prompt read as that session's first. Never on a question, on work with nothing to ask about, or on a slash command; never in an unattended run (`permission_mode: bypassPermissions`); and quiet for the three prompts after it fires. A report a handed-off chat sent back rides the same context, and so does one line when where the chat is working has changed since it was last told, and one line naming the files the operator changed in the chat's folder since its last turn (a Human edit, ADR 0084 §8), which the app reads from the event log and which is not repeated once a turn has carried it |
| `pretooluse` on `Bash` | the guards below, then the persona tool gate |
| `pretooluse-read` on `Read`/`Grep` | the vault guard on those tools (*Vault read*, below) |
| `pretooluse-edit` on `Write`/`Edit`/`MultiEdit` | the state-directory guard (*A hand-written state file*, below); in a sandboxed Claude Code chat, an edit of purlis's own configuration handed to the app as a proposed change, and the tool refused (#1975, `toolhooks::pretooluse_edit_proposing`); in any Claude Code chat, an edit of a plane skill's file handed over the same way and kept as a draft skill (#2772) |
| `pretooluse-dispatch` on `Task`/`Agent` and on purlis's `dispatch` tools | refuses a sub-agent call whose type is a persona, and names the dispatch route (*A sub-agent named for a persona*, below), and refuses purlis's `dispatch` and `dispatch_report` tools to a sub-agent (*A dispatch from a sub-agent*, below) |
| `posttooluse` on `Write`/`Edit`/`MultiEdit`, in a plane | warns when a file the project's save takes looks like it holds a secret (*A line that looks like a secret*, below); says what the workspace flow expects on the first edit in a LIVE workspace's clone; and every twelfth change without a memory, reminds the session to record one |
| `posttooluse-skill`, in a plane | logs which skill the active persona used |
| `posttooluse-dispatch` on `Task`/`Agent` | tells the harness nothing: it logged a persona sent out as a sub-agent, which a persona never is now. The app hears that a helper came back, which ends "waiting on a helper" in the chat's line of what it is doing |
| `permissiondenied`, Claude Code only | answers nothing, so the refusal stands, and tells the app that Claude Code's own check (its auto-mode classifier among them) refused a call, on the line every tool hook sends: the tool by Claude Code's name for it and the digest of its arguments. The app writes it as a block by the harness's own check (`stop.block`, source `harness_check`, R-094). The check's `reason` is never sent nor written. An event of its own, so a Claude Code that does not know `PermissionDenied` drops this hook alone and keeps every other (2.1.323 says of an event it does not know "entry ignored at runtime"; measured on claude 2.1.323 only, and no version from before the event has been run with this file yet). Codex fires no such hook and is not armed with it |
| `posttooluse-message` | no longer wired. An installed plugin that still names it is answered with exit 0 and nothing else |
| `posttooluse-blocked` on `Bash`, `BashOutput` and `Read`, and `posttoolusefailure-blocked` on `Bash`, in a chat the app started sandboxed | read the `<sandbox_violations>` block Claude Code appended to the command's result first: the sandbox's own record of each refusal (Seatbelt's lines, which name the process, the operation and the exact target, and its proxy's `deny network-outbound host:port (reason)`, one block per host), which names the socket, service, file or host whatever the program printed or ended with (ADR 0093); and, from the command's standard error, an egress proxy's refusal, a lookup the sandbox refused a program that resolves a host itself (macOS's resolver, curl, git, ssh, psql, Go's "no such host", Node's `ENOTFOUND`), a refused local socket (a dial the sandbox refused with "operation not permitted" anywhere, and Docker's own "permission denied" sentence only on macOS, where the sandbox says it, never a socket's own file mode, #1637), and a program's own "Operation not permitted" for a path outside what the chat may write. **A refusal of the network is read from standard output too** (#1663): a command run with `2>&1`, a failed command's error, and a background command's output file read back with `cat`, with the harness's own tool for it, or with `Read` (#1683: `Read` only of a background command's output file, an `<id>.output` file in a `tasks` folder, and nothing else it reads; a `Read` or `BashOutput` is never said as what the chat is doing); there a line counts only when it ends where the refusal's own words do, so a file that quotes them is not a block, and it never names a host to allow. Each block goes to the app as an operation and the kind of path or host, and as purlis's own only when the process the sandbox names is `purlis`. The host travels (#1663): a refused connection's host and port as a grant would name it, and the host a refused lookup was of, shown and never offered to allow; both are kept with the block in this machine's network record (`<data>/network/<project key>.jsonl`, as `target` and `looked_up`, #1662), checked as a grant checks a host. So do a refused socket's path and a refused system service's name (ADR 0093), which the Notice offers to allow, judged again as a grant before anything is kept. Never any other path, the command or its output. A chat purlis wraps (Codex, opencode) has each host its proxy refused told to the app by the proxy itself, by name, so its hook leaves refused hosts to it. **Codex** (#1663) is armed with `posttooluse-blocked` alone: codex-cli 0.147.0 calls every shell tool `Bash` to a hook and hands what the command printed on both streams as one string at `tool_response` (read from its source; `plugin::CODEX` cites where), which is read as standard output is, so a refused lookup, a refused socket and a printed refusal raise a block, and a program's own refusal of a path does not. Codex has no `PostToolUseFailure`, and a command still running when its call returned is read when a later poll sees it finish. Adding the word changes the hooks Codex asks the operator to trust, so it asks once more. Once the app has taken a block, the chat is told in that turn, as `additionalContext` in fixed words, what was blocked, that the person has a Notice, and to say so and wait rather than work around it (#1631); the window shows a notice on the chat's tab and `purlis doctor` counts them (#1338). A task whose turn ended on a block's Notice is waiting on the person, and the chat that dispatched it is told so at its next turn, in fixed words (#1663) |
| `posttooluse-ownwork` on `Monitor`, `Workflow`, `CronCreate` and `ScheduleWakeup`, in a Claude Code chat the app started | tells the harness nothing. The app is told the piece of the chat's own work the call started (#5750): its kind, its id, its description or command, a cron's schedule and prompt, a wake-up's due time, and where Claude Code writes its output, so it is on the chat's record of own work though a kill cuts the turn mid-way. `posttooluse-blocked` and `posttooluse-dispatch` tell the same of a command moved to the background and of an agent launched in the background, and each `Stop` says again what is in flight, which the record takes as the authority. Read by the app only at a reopen, for the wake line (ADR 0068 as amended 2026-11-08) |
| `posttoolusefailure-blocked` on `Bash`, and `posttoolusefailure-purlis` on purlis's own tools (`mcp__purlis__.*`), Claude Code only | also catch a failure of purlis's own (#5697, `caught`): a `purlis` command, the last program of its line, that exited 70, the one code purlis exits with for an internal failure (a panic, a state it has no arm for), and never for a refusal, a policy's block or a usage error; and a purlis tool whose error says it failed inside purlis. `purlis secret exec` ends with its command's own status, and is never read. The hook hands the call (`purlis` and its subcommand words, or the tool's name), its exit and its error, cut to 2 KiB, to the app as a Report draft, which the app scrubs and holds for the Inbox only with the person's yes to Agent drafts. A sandbox block of purlis's own operation (#1338) is held by the same road. A failure held again from the same chat while its draft waits holds nothing more. The hook answers the harness nothing: the chat is told once, on its next turn, that a draft exists, and asked to add what it was doing with `purlis report bug --adds <draft>` |
| any other `pretooluse…` or `posttooluse…` word | **blocks** the tool call, with the reason on stderr |
| any other word | exits 1 with the reason on stderr, and blocks nothing |

**A reporting hook never blocks.** A harness reads exit 2 as "block", and on `Stop` that
would make the session carry on instead of ending, so every failure on a reporting hook is a
silent exit 0 and the window keeps the last state it was told.

**A tool hook word this binary does not know blocks, and that is deliberate.** Refusing a
tool call is the only safe thing a program that checked nothing can do; answering `allow`
for a guard it has not got would be a hole that looks like a guard. Every word the plugin
wires is answered, so this only ever meets a word nobody has invented yet.

**A guard that dies refuses where the project's policy enforces what it judges** (#7067). A
guard that cannot start, times out, is killed or exits with a code other than 0 or 2 is a
failure, which Claude Code takes as its hook's `onFailure` says. A chat the app starts arms
each guard with `"block"`, and its start loosens one to Claude Code's default, `"continue"`,
where no family of `[policy]` that the guard judges is at `enforce` (`hookreg::Handler::judges`,
[ADR 0125](../../../docs/adr/0125-blocks-are-off-by-default-and-opt-in-per-family.md)). So under
`watch`, which enforces `secrets` and `guards.credential`, a dead Bash or Read guard refuses the
call, and under `open` none does. A family `[policy]` does not switch yet does not count. The
permission hook keeps `"continue"` under every policy: when it dies, nothing is allowed, and the
pane asks. Codex has no such option (0.147, 0.169): a guard that dies there lets the call run, a
declared gap. A chat outside the app, on the copy `purlis plugin install` writes, keeps its guards
in that copy, with Claude Code's default.

## The guards

These are what `charter hook pretooluse` answers on a `Bash` call, and the two guards on the
file tools beside it. Every one of them **denies**. None of them asks: purlis holds no nudge
on the Bash tool.

The guards about the shell itself (the secret leak and the two substitution guards) run in
any directory. The ones whose subject is a control plane (one credential, the two plane-root
guards, the release floor and the handoff guard) run only inside one, because a denial about
a control plane that does not exist explains nothing to the person reading it.

A denial from these is **the rule working, not a bug** — the single most common thing
mistaken for a defect. Each prints why, because a developer who reads the reason learns the
rule while one who reads a bare refusal files an issue.

- **Secret leak.** A purlis invocation carrying `--reveal`, or a **known** file-reading
  program whose argument, as written, spells a path under `.charter/`. It is a name-based
  check on the argv it can see, and that is its ceiling: an interpreter (`python3 -c`,
  `node -e`), a program not on the list (`base64`, `cp`, `jq`, `cut`,
  `git show HEAD:<path>`), or a shell string (`sh -c 'cat .charter/vaults/db.json'`, which
  is one argument here and is not re-parsed) is not covered. Widening the list is not the
  fix — the missing name is always the next one, and false positives arrive immediately.
  "Argv" now means the real one. A wrapper (`env`, `sudo`, `command`, `xargs`, `watch`,
  `flock`, `script`, `parallel`, `caffeinate`, `arch`, `gtimeout`, `busybox` and the applet
  it is handed, `purlis secret exec … --`, a `{ … }` group, a `then` branch, a `coproc` with
  or without its name) does not change what the program is. Where one of them hands a shell a string instead (`watch` with anything more
  than plain words, `flock -c`, `script -c`, `parallel` with such a command), the string is
  read by every guard that reads a string a shell runs, as `sh -c '…'` is. Every shell that
  runs a string is read that way: sh, bash, zsh, dash and ksh; busybox's `ash` and `hush`; the
  ksh family under its other names (`mksh`, `lksh`, `oksh`, `loksh`, `pdksh`); `rbash`; `yash`,
  whose `--cmdline` is its `-c`; `posh`; `csh` and `tcsh`; and `fish`, whose `-c`/`--command`
  and `-C`/`--init-command` are read in every spelling its options take, and whose own
  keywords in front of a command (`and`, `or`, `not`, `begin`) are read past, in a string
  it is handed and in a script piped or fed by heredoc to it. And where a wrapper opens a
  file *itself* (`xargs -a <file>`) that file counts as read, even though the program named
  on the line is something else. A **redirection** is neither the program nor an operand: it
  may sit in front of the command (`< <vault> cat`), and the target of an input redirection
  is a file the shell opens whatever the program does with it (`tee < <vault>`). A **command
  boundary is an operator the shell would interpret**, so a quoted or escaped one is an
  argument and not a boundary (`cat \) <vault>` reads the vault), and the `&` inside the
  redirection `>&` is not the control operator `&` (`cat 2>&1 <vault>` is one command);
  while a newline *is* a boundary exactly as `;` is — every line of a multi-line command is
  its own command. A **heredoc body** reaches the guard as those commands whenever something
  runs it: a shell that opens the `<<` (`bash <<'EOF'`), or one anywhere in the opener's
  pipeline (`cat x && bash <<'EOF'`, `cat <<'EOF' | bash`), so a vault read on any of its
  lines is denied wherever the reader on the line stands — it is the command that opens the
  `<<`, and its pipeline, that decide, not the first word. A shell inside a **loop or
  conditional** the body is piped into (`cat <<'EOF' | while read l; do eval "$l"; done`) counts,
  and an executor is still seen when it stands behind ANSI-C `$'…'` quoting. **The pipeline is followed across
  lines**: a trailing `|` continues onto the command after the heredoc body (`cat <<'EOF' |`
  … `EOF` … `bash`), and a backslash-newline splices before it, so the downstream shell is
  seen either way. **Newlines, quotes and comments are read as bash reads them across lines**:
  a `<<` inside a quoted string that spans lines opens no heredoc, a comment ending in `\` is not
  spliced into the next line, and — when the command cannot be tokenised at all — it is still cut
  into lines on the newlines bash makes a boundary (not one inside an unclosed quote, not one a
  live backslash spliced away) rather than collapsed on whitespace, so a read on the line after a
  `cd` is still seen. A **quoted** heredoc fed only to a
  reader (`cat <<'EOF'`) is stdin data: its body is dropped, so a document naming these paths
  is not refused as a read of them.
  That body ends where bash ends it: `<<'EO'F`, `<<"EO"F` and `<<E\OF` are all heredocs whose
  delimiter is `EOF`, because quotes are removed per character and the pieces join. So are
  `<<$'E\x4fF'` (ANSI-C quoting is decoded) and a `"…"` delimiter split by a backslash-newline,
  and `<<'A B'` is a heredoc whose delimiter holds a blank. Every guard reads a heredoc this one
  way — which `<<` opens one, where its body ends, whether it expands — so no two guards read
  the same heredoc differently. A body whose terminator never arrives is not dropped at all,
  since that is what a misread delimiter looks like. Nor is the body of a heredoc opened inside
  a `$( … )` or backticks that close on the same line (`x=$( cat <<'EOF' )`): bash 3.2 and zsh
  run the lines after it as commands where bash 5 reads them as the body, so they are read as
  commands a shell runs. The same goes for a `$"…"` delimiter, which bash ends at `EOF` and zsh
  at `$EOF`.
  A **commit message on stdin** is the same data on the same terms: the quoted body of
  `git commit -F -`, `-F-`, `--file=-` or `--file -`, git's global options before `commit`
  included, is dropped when no executor is in its pipeline, so a message describing purlis's
  own layout is not refused. Any
  spelling of `--edit` keeps it visible, because git hands the message to the editor and
  `core.editor=sh` runs it; so does a redirection target spelled like the flag (`> -F-`), which
  leaves the heredoc to the editor's stdin. The recogniser is narrow on purpose, and each
  spelling it does not read keeps the body visible rather than hiding one: `git tag -F -` and
  other subcommands, an alias, a short cluster (`-aF -`), an abbreviation (`--fil=-`), `-F -`
  after `--`. What git does with the message after storing it is outside the guard, as a
  script file is: a `commit-msg` hook that runs the file it is handed runs the message.
  A **PR or issue body on stdin** is data on the same terms: the quoted body of
  `gh pr create`, `gh pr comment`, `gh issue create` or `gh issue comment` given
  `--body-file -`, `--body-file=-`, `-F -` or `-F-` is dropped when no executor is in its
  pipeline. Before that, one
  apostrophe in a body left the call unparseable, the body's words became operands of a
  `| tail -1` after it, and two neighbours such as "`~`." and "charter" joined into `.charter`
  and were refused as a vault read. `-e`, `--editor` and a short cluster holding `e` keep the
  body visible, as a redirection target spelled like the flag and `-F -` after `--` do; gh 2.83.2
  opens no editor on a body from stdin, but the refusal does not rest on that. `gh pr edit`,
  `gh release … -F -`, `gh api --input -` and `-dF -` are not read. A line holding an
  **escaped** backtick (`` --title "keeps its \`~/\`" ``) is attributed like any other; an
  unescaped backtick, including one behind an escaped backslash (`` \\` ``), is a substitution
  and leaves the line unattributed.
  A body file naming a vault is the opposite case: `-F -` is stdin data, but
  `gh pr create -F .charter/vaults/x.json` (and `--body-file`, `--notes-file`, `-T`/`--template`,
  and `gh api --input <path>` / `--field key=@<path>`) READS that file and uploads it to the
  forge — worse than printing it, because the value lands on the forge. `gh` is not a printer
  and so is not in the reader allowlist, but these flags name a file it opens, so their operand
  goes through the same vault check a reader's does. An ordinary body file
  (`-F notes.md`) and `gh api -f/--raw-field key=@path` (a literal string, not a file) stay
  allowed. A release ASSET named positionally (`gh release create v1 <path>`) is uploaded too
  and is not covered here — a separate finding, not this flag check.
  An *unquoted* body stays visible instead, because the shell expands it before the reader
  sees it and a `$( … )` in it would run. And `#` starts a comment only where a word starts. Position counts too: `{` and `}` are reserved words, so bash passes them as
  plain arguments anywhere but command position and `cat { <vault>` is one command that
  reads the vault. Beyond that: an unparseable quote does not hide the commands after it,
  an **unquoted** `$( … )` substitution is read both as the command it runs and as the word
  it becomes, and a relocation counts however it is spelled (`cd`, `pushd`, `env -C`,
  `sudo --chdir`). The **path** is normalised before the match — redundant separators,
  `.`/`..` segments and letter case — so `.charter//vaults/db.json`,
  `.charter/./vaults/db.json` and `.CHARTER/vaults/db.json` all answer the same as the
  plain form. Two things it still cannot know. A *different* path holding the same bytes: a
  vault registered outside `.charter/`, a copy of a vault at a path you named, or a symlink. And anything a **shell** does to the operand after the hook has
  answered — a glob (`cat .charter/vault?/db.json`), a variable (`V=…; cat $V`), a quoted
  substitution, brace or tilde expansion. The hook runs on the command line, never on what
  `sh` turns it into, so each of those is `cat` on the same inode and allowed. **What it
  does not catch is written down** — see *Where the secret-leak guard stops*, below, for
  why that is the honest scope rather than a defect.
- **Vault read.** The same invariant on the `Read` and `Grep` tools, which never reach the
  Bash matcher (`charter hook pretooluse-read`). A `Read` or `Grep` naming a vault path is
  refused, and so is a `Grep` that would walk into the plane's state directory — one with no
  path searches the directory it stands in, which is the commonest spelling of that walk —
  unless its `glob` selects nothing in there. Like the leak guard it runs in any directory,
  because `$PURLIS_HOME` can put a real vault within reach of one that holds no
  `charter.toml`.
- **Plane-root branch move.** The plane is not a work tree (ADR 0008); a branch switch there
  is almost always meant for a clone. `--detach` counts — with an operand, without one, and
  with the plane's own default branch as the operand, which is the one spelling that used to
  slip past. What is always allowed is putting the root back **on** its default branch
  (`git checkout main`), which is a different thing from naming that branch:
  `git checkout --detach main` names it and leaves HEAD attached to nothing.
  Restoring a file does **not**: `git checkout` is two commands wearing one name, and which
  one you typed is settled by asking git whether the operand resolves as a revision or names
  a path it tracks — so `git checkout <path>` and `git checkout <tree-ish> -- <paths>` run
  here exactly as `git restore <path>` always has. Where a branch and a tracked file share a
  name the answer is genuinely ambiguous, git breaks the tie in favour of the ref, and the
  denial says *that* and names the two unambiguous spellings rather than assuming a branch.
  The options are read the same way round: the restore gate opens only when every option
  present is one purlis can place as restore-only, because an option decides what its
  operand means — `git checkout --orphan README` creates a branch called `README`. An option
  purlis cannot place is refused rather than assumed harmless, value forms included
  (`-bREADME`, `--orphan=README`), which costs a false denial on a restore-only flag nobody
  has added to the list yet; `git restore <path>` needs no flags and is always allowed.
  Aliases are followed before the guard stands aside — `co = checkout` makes `git co
  feature` the same branch move — including chains, aliases carrying their own options,
  `!git checkout`, and `git -c alias.co=checkout co …`. A `!`-alias that is not a plain
  `git …` is not read (refusing every shell alias here would refuse `s = !git status`), and
  neither is `--config-env`. **These routes all reach the same verdict** — the list is what
  is covered, not a claim that every route is: the cwd, a `cd` earlier in the same command,
  `git -C <path>` — absolute or relative, and relative means *relative to the shell*, which
  is the fix for `git -C ../../.. checkout <branch>` reaching the root from a clone — and
  the three options that name a repository without naming a directory to stand in:
  `--git-dir`, `--work-tree` and their `GIT_DIR` / `GIT_WORK_TREE` environment spellings,
  attached or separated, composing with `-C`. The cwd is a subject of every
  git command, including one that names a `--work-tree` elsewhere: with no `--git-dir`, git
  discovers the repository from the cwd, so the refs that move are the cwd's. And *which
  repository a `--git-dir` belongs to* is asked of the filesystem rather than of the string,
  so `<plane>/.git`, `<plane>/.git/./` and `<plane>/.git/refs/..` are one question — a
  lexical parent made the last of those a live bypass for a round. What it still does not
  place is a `--git-dir` pointing at a **linked worktree's** git dir, whose HEAD is that
  worktree's and not the root's; that one is a missed denial, never a wrong one. A fourth
  spelling of the work tree is in no token at all: `core.worktree` in a repository's own
  `.git/config` makes the named directory that repository's working tree for every command,
  so `git checkout <branch>` typed in a workspace clone wrote into the plane root and the
  guard saw a plain checkout in a clone. The repository's config is read now — the one
  invocation-derived subject that costs a disk read, at 13–65 µs, stated in
  purlis's git-config reader along with the routes it declines: `git -c core.worktree=…` on the
  command line (git ignores it, so it reaches nothing), `include`/`includeIf`, and the
  global and system configs. A `-C`
  counts as git's
  change-directory global only **before the subcommand**, which is the only position git
  reads one in — so `git switch -C <branch>`, where `-C` is `switch`'s own `--force-create`,
  is the branch creation it is rather than a directory called `<branch>`. Every one of those is a row in
  the guard's corpus, crossed with the commands rather than listed beside them. The walk also carries the **environment a command
  line establishes for its later segments**, so `export GIT_DIR=<plane>/.git && git checkout
  <branch>` reaches the same denial the attached `GIT_DIR=… git …` does — as do `declare -x`/`typeset
  -x`, `GIT_DIR=…; export GIT_DIR`, and a bare assignment under `set -a`, one an `eval` makes
  among them, and one after an `eval` that ran `set -a`. A bare
  `GIT_DIR=…;` segment on its own is *not* one of them, because a shell exports nothing
  there. That environment only ever grows: `unset` and `export -n` are not modelled, since
  forgetting a variable is the direction that opens a door. What is still outside it is the
  same boundary `cd` has — a `$(…)`, a sourced file, and a `GIT_DIR` already in the
  session's environment before the hook ran, which the `PreToolUse` payload does not carry
  at all. A directory the same command makes or re-points before git runs (the target of an
  `ln`, `mv` or `cp`, or a `.git` file a redirection writes) does not exist yet, or is still
  what it was, when the guard reads it, so it is read off the line instead: git sent there is
  refused as a directory purlis cannot name (#1326). **A string a shell is handed to run is
  read as a line of its own** (#1325): `sh -c '…'` and every other shell's `-c` above, `eval`,
  and a here-string. It starts in every directory that shell may be in (a `cd` before it, a
  wrapper's chdir flag), with the environment the line exports to it and its own
  assignments, and what it makes or re-points counts for the rest of the line. A `cd` inside
  `sh -c` moves only that shell; one inside `eval` moves the line's, and so does what an
  `eval` exports, for every segment and string after it. What a pipe feeds a shell that
  reads its script from stdin (`echo '…' | sh`, read as the other guards read it) and the
  command a `find -exec` runs are read the same way, from where that shell or that `find`
  runs (anywhere, for `-execdir`). A heredoc body is read as lines of the command already,
  and one fed to fish is read again with fish's keywords read past. A string nested deeper
  than the guards read, or more strings than a line's length lets it read in time, is
  refused unread where it may name git; so is a branch move after more loose `cd`s than the
  walk spells, since the shell may then be anywhere. A shell with a grammar of
  its own (`nu`, `elvish`, `xonsh`, `pwsh`) is not read.
- **Plane-root history wipe.** A `git reset --hard` (or `--merge`/`--keep`) in the plane root
  that would take commits off the branch which no remote has a copy of — the command that
  destroyed eleven memory commits in one session. Only that: the unstage
  (`git reset HEAD -- <path>`), `--soft`/`--mixed`, a reset with no ref, and any reset over
  commits that are already pushed all run untouched. It clears itself — `purlis save` lands
  the commits and the same command is allowed. It follows **aliases** exactly as the branch
  guard does — `wipe = reset --hard` makes `git wipe origin/main` the same command, and so
  does `git -c alias.z='reset --hard origin/main' z` — and shares every route above,
  so `git --git-dir=<plane>/.git reset --hard <ref>` from a clone is refused too.
- **Project-root update a sandbox would stop partway.** Asked only of a chat the app sandboxed
  that may write the project's root folder. A chat's sandbox never lets it write the project's manifest
  or what a program run later loads code from (`.claude/skills`, `.mcp.json`, `.vscode` and
  the rest of ADR 0067 §5), and git checks a tree out file by file: it writes each file it may
  and skips each it may not. A `git rebase origin/main` there left most files as the remote
  has them and the rest, and HEAD, as they were, with no `rebase-merge` or `ORIG_HEAD` to say
  an update was tried. So a command that rewrites the tree from another commit is refused
  before it starts: `pull`, `rebase`, `merge`, `cherry-pick`, `revert`, `am`, `stash pop`,
  `stash apply`, `stash branch`, `bisect`, `read-tree -u`, a `reset --hard` (or `--merge`,
  `--keep`) to another commit, and a `checkout` or `switch` of a branch the root is not on,
  the default branch included. The refusal says why, and that the person updates the
  project with the window's **Update** (in the Saving view, and on the incoming count in the
  title bar): purlis then brings the remote's commits in outside any sandbox, replays the
  project's own commits on top, and leaves the project exactly as it was where it cannot.
  Where the app runs the chat, the refusal also raises a needs-you item on it that says the
  chat asks for an update; the person presses Update, the chat presses nothing.

  **The way back is never refused.** Putting files back as the current commit has them
  writes only towards it: `git restore --source=HEAD --worktree -- <paths>` (with
  `--pathspec-from-file` too), `git restore <paths>`, `git checkout -- <paths>`, `git
  checkout HEAD -- <paths>`, `git reset --hard` with no commit or with `HEAD`, and `--abort`
  or `--quit` of a rebase, merge, cherry-pick, revert or `am`. One that names a file the
  sandbox denies is refused up front and names it, with the `git restore` command the person
  runs for that file. A restore from another commit runs where every path on the line is a
  file that is there now; a folder, a pattern or a list in a file is refused, since purlis
  cannot tell what it reaches.

  `git checkout HEAD` with no path after a `--` on the line (the paths in a file, or handed
  over by `xargs`) is still read as a branch move, by every chat's guard, and its refusal
  names the `git restore` spelling above, which cannot move HEAD.

  The same holds for purlis's own saves. `purlis save` and `purlis save --pull` run inside
  the chat's sandbox, so where the remote's commits change a file the sandbox denies they
  bring nothing in, say which files, and leave the commit local for the window's save.
- **A clone's or a branch folder's update a sandbox would stop partway.** The same failure
  outside the root, asked only of a chat the app sandboxed. The later-code names are denied
  in every folder a chat writes, and plenty of repositories track one (`.vscode/`, `.husky/`,
  `.claude/settings.json`, `.mcp.json`, `.envrc`). Measured in a clone: a `pull`, `merge`,
  `rebase` or `reset --hard` whose other commit changes such a file writes every other file
  and fails, with the commit unmoved; a `checkout` or `switch` does the same and reports
  success, at the new commit, with that file left behind as if the chat had changed it; a
  `clone` writes what it can and leaves its index empty.

  Here the guard is precise. Before the command runs it asks git which paths differ between
  the folder's commit and the commit the command moves it to, and refuses only where one of
  them is a path the sandbox denies. The refusal names those paths and says the person runs
  the command in their own terminal. A move that touches none of them runs, in a repository
  that tracks such files too. Asked this way: `checkout` and `switch` of a branch or a commit
  (also `-b`, `-c`, `--detach`, `-t`, `-`, and a bare word one remote has a branch for);
  `merge <commit>` and a bare `merge`; `rebase <upstream>` and a bare `rebase`, which also
  answers for every commit it replays; `cherry-pick <commit>` and `revert <commit>`; `stash
  pop` and `stash apply`; `reset --hard|--merge|--keep <commit>` and a restore from another
  commit, which also answer for a denied file changed in the folder.

  Where the other commit cannot be named before the command runs, the guard refuses only
  where the repository tracks a denied path at all, and says how to make the move one it can
  check:
  - `git pull` fetches its commit itself. Run `git fetch` on its own, then `git merge
    --ff-only @{u}` or `git rebase @{u}`.
  - A move with a command that may write before it on the same line (`git fetch && git rebase
    origin/main`, `gh pr checkout 7 && git merge main`, a script, a redirection into a
    file): the name, or the commit the folder is at, may move before git reads it. Run it as
    a command of its own. A `cd`, what only reads or prints, and git that only reads
    (`status`, `log`, `diff`) may stay before it; anything may come after it.
  - `rebase -i`, `--onto`, `--exec`; `merge` of several commits or with `-m`, `-s`, `-X`;
    `cherry-pick` of a range or several; `am`, `bisect`, `read-tree -u`, `stash branch`,
    `switch --orphan`; an option the guard does not know; a name that does not resolve.

  Never refused: restores to the current commit, `--abort` and `--quit`, and `--continue`
  or `--skip` of a rebase, cherry-pick, revert or `am`, whose start answered for every commit
  it replays. A restore that names a denied file is refused with the `git restore` command
  for the person's terminal. A move sent to a folder the guard cannot name (a variable, a
  glob), or with git pointed at a repository by `--git-dir` or `GIT_DIR`, is refused and told
  to spell the folder out, whatever that folder's repository tracks; so is one whose line
  sets `core.worktree`. One line is asked about four moves at most. The way back is not
  counted.

  The guard fails closed where it cannot ask. A repository purlis could not read (its `.git`
  names a git directory purlis does not follow, or git did not answer) is not taken for one
  that tracks nothing: a move there is refused, and the way back is not. A word git may take
  for an alias the guard could not read (the line sets configuration it does not read, or
  the alias leads on past where it follows) is judged as a move it cannot name. A command
  run below a clone's top is asked about the clone it is in. A `checkout` or `switch` is
  asked about the branch of a name before a tag of it, and about the one remote branch of a
  name nothing else has, as git reads it there.

  A redirection on the line (`2>&1`, `> /dev/null`, a pipe into `tail`) is the shell's, not
  git's: `git rebase <upstream> 2>&1 | tail -5` is judged as `git rebase <upstream>`.

  A path the folder's own sparse checkout leaves out is one git does not write, and is not
  counted, where nothing on the line can change that checkout: the move is the only git that
  writes on its line, every option it takes is on its own subcommand's short list of options
  spelled out whole that change nothing about which paths git writes, no configuration and no
  editor is set anywhere on the line (`-c`, `--config-env`, any `GIT_*` variable, `EDITOR`,
  `VISUAL`, an export of one), and every git on the line is
  read, its alias included, and none is `git sparse-checkout`. Then, where `core.sparseCheckout` is on in the folder, git's own `sparse-checkout
  check-rules` says which paths those are. Otherwise, or where git does not answer, every path
  counts. A word spelled like a redirection but quoted (`'>'`) is an operand: on such a line
  nothing is read as a redirection.

  A folder with no commit yet (after `git init` and a `fetch`) has nothing to compare with:
  a move there answers for the whole tree of the commit it lands on. So does any checkout,
  hard reset or restore in a folder that has a commit and was never checked out (a clone
  made with `--no-checkout`): it is refused where that tree holds a denied path, and told
  the person's command that finishes it. Where git does not say what commit a folder is at,
  a move does not start.

  **`git clone`** of a repository on this machine is asked what it tracks and refused where
  that includes a denied path, with `purlis clone <repo>` (the app makes the clone, whole)
  and the person's terminal as the ways through; a `file:` source is one too. A clone from a URL cannot be asked before
  it is fetched, and runs. `--no-checkout`, `--bare` and `--mirror` write no file and run.
  A source under `~/` is judged where the shell puts it, in the home folder, and as a folder
  named `~` too, since a quoted `~` stays one. A source only the shell can name is refused
  and told to spell it out: a variable, a command substitution, `*` or `?`, a `[…]` or `{…}`
  the line does not quote whole, `~user`, or `~` on a line that may set `HOME`. A remote
  written out as far as its host (`https://…/$REPO`, `git@host:o/$REPO`) runs, as any URL
  does. The options are read as git reads them, bundled short ones (`-qb main`) and any
  unambiguous start of a long one (`--bran main`) included; a clone with an option purlis
  cannot read so is refused, since which word is the source depends on it.

  **And a net under it.** When a git command a sandboxed chat ran says it could not write a
  later-code file ("unable to create file …", "unable to unlink old …", ending in the
  sandbox's refusal: "Operation not permitted" on macOS, "Read-only file system" or
  "Permission denied" on Linux), the chat is told in that turn that the folder is half-updated, not to commit
  from it, and the way back: `git restore --source=HEAD --worktree -- :/` where the commit
  did not move, the person's `git restore` of those files where it did, and for a clone the
  person's `git -C <folder> restore --source=HEAD --staged --worktree -- :/`.

  git is asked through the hardened runner alone, with no global or system configuration,
  and only by plumbing that compares commits or reads the sparse patterns: no file is read
  through a filter and no
  program a repository's configuration names is started. A path that reads as prose is
  counted in a refusal and never repeated.
- **`git add` or `git commit` in a branch folder purlis made** (#3830). A branch folder keeps
  its index in its clone's `.git/worktrees/<name>`, which every sandboxed chat's sandbox
  denies writing, so these stopped on "Operation not permitted" and raised a sandbox Notice
  for you, though the chat could fix it itself. Asked only of a chat the app sandboxed, and
  only in a folder git's own record places at `workspaces/<ws>/.worktrees/<repo>/<piece>`;
  refused before it runs with the command that commits there, `purlis worktree commit -m
  "<message>" <path>…` (or `--all` in place of the paths), which the app runs outside the
  sandbox on the folder's branch. A worktree you made yourself with `git worktree add` is
  left to the sandbox. A `cd` to a folder named on the line is followed where every command
  on it runs in one shell in turn (`&&`, `;`); a `cd` in a subshell or a pipeline, or a move
  the guard cannot place (`cd $X`, `cd -`, `popd`), leaves the line to the sandbox. Read-only
  git and the dry runs (`add -n`, `add --dry-run`, `commit --dry-run`) run.
- **Plain git in a branch folder another live chat holds** (#3931). A branch folder has one
  live writer (#3901). A chat the app started without the sandbox runs git itself, so its
  guard reads the line for git that writes the folder's branch (`git commit`, `merge`,
  `cherry-pick`, `revert`, `am`, `pull`, `rebase`, `push`), every one on the line, placed as
  the arm above places it (and `env -C <folder> git …` too), and asks the app whether this chat
  may write there. A folder no live chat holds is taken by the chat. A folder another live chat
  holds is refused, naming that chat and how to hand the folder over, in the words `purlis
  worktree commit`, `update` and `push` are refused in. **A guard with no answer lets the call
  through**: with no app, one that does not answer within the guard's wait, or any answer but
  that another live chat holds the folder, the git runs, since this keeps chats from colliding
  by accident and is not a wall. Your own terminal, a harness you start yourself, and a purlis shell
  are never held to it. Dry runs and `--abort` run.
- **One credential.** SSH to a forge, `GIT_SSH_COMMAND`, `-S`/`--gpg-sign`, and the
  `core.sshCommand` family that reaches the same transport by another road (`-c`,
  `--config-env`, `GIT_CONFIG_KEY_n`, and a `git config` write of it). This one *is*
  expressible as a pattern and stays in the hook anyway, so it can explain itself — see
  [git-policy.md](git-policy.md) and ADR 0014.
- **Release floor.** A run the harness reports as `bypassPermissions` may not create a tag,
  push tags, or `gh release create` / `gh pr merge` (and glab's equivalents).
  `bypassPermissions` means *stop asking me*, not *stop knowing things*, and a published
  version number can never be reused. The line runs between *opening* a request and
  *merging* one: `gh pr create` is deliberately not on this list. The floor also refuses
  `purlis change land`, which merges one member of a cross-repo change: it is attended only.
  The floor reads every level of a command whole (a substitution, a shell's script, an alias),
  so its whole reading of one command is held to six times the command's length plus 64 KB,
  and a command past that is refused as one it cannot read (#1409).

- **Forge body substitution.** A `gh`/`glab` command that publishes prose — `issue
  create|comment|edit`, `pr create|comment|edit|review`, `release create|edit`, `gist
  create|edit`, and glab's `issue`/`mr` `create|note|update`, `release create`,
  `snippet create`; and, where the text is on the line, gh's `issue|pr close|reopen
  --comment`, `project item-create`, `project item-edit --body|--title|--text` and
  `agent-task create`, and glab's `incident note` and `work-items create|update` — may not
  carry a command substitution the shell would **run**, and the
  same holds for a process substitution: `<(…)` and `>(…)` wherever they stand unquoted, and
  zsh's `=(…)` wherever zsh runs it.

  ```bash
  gh issue create --body "run `env` first"     # DENIED — the shell runs env, gh gets the output
  gh issue create --body 'run `env` first'     # allowed — one character, and it publishes the text
  ```

  Inside double quotes a backtick is command substitution, and a body is the one argument
  where that collides with markdown: writing a code span and writing a shell command are
  the same character. An agent filing an issue hit this and published sixty-four
  environment variables — vault tokens included — into a public body. Nineteen other issues filed
  the same night used the same shape and were harmless, because the backticked text was not
  a runnable command; the pattern was wrong in all twenty.

  **The remedy the denial names is `--body-file`** — a path, or `-` with a **quoted**
  heredoc (`<<'BODY'`). An *unquoted* `<<BODY` expands exactly the same way and is denied
  too, which matters more than the `--body` case now: that is the spelling an agent
  following the rule and forgetting the quotes will write.

  **What it claims is the shape of the line, and nothing else.** The value is out of its
  reach in both directions: at `PreToolUse` the substitution has not run, and by
  `PostToolUse` the issue is already public. So this is a refusal of a shape, not a promise
  that a credential stays off a forge. Three limits follow from that
  and are stated rather than left to be found: a **`--body-file` whose file already holds
  the text** is not covered (nothing expands on that path, so there is no shape to see);
  **`git commit -m "… `x` …"`** is out of scope; and the check is scoped to the
  **whole Bash call**, not to the
  body argument, so `cd "$(git rev-parse --show-toplevel)" && gh pr create --body-file b.md`
  is refused as well. Narrowing that means deciding which argument a substitution lands in,
  which means putting a shell inside the guard — the failure the leak guard already
  documents. Run the substitution in a **separate** Bash call instead; each is judged alone.

  The commit-message limit is worth its own paragraphs, because the obvious reason for it is
  wrong and the real one took a measurement. It is **not** that a commit matters less. On
  the axis the forge case turns on — *can this be undone* — a commit message is **worse** than an
  issue body: a body is replaced in one call, while a pushed commit needs a history rewrite,
  and a rewrite reaches neither forks nor existing clones nor the forge's caches. Visibility
  is not reversibility.

  **The commit surface has since been enumerated**, against real `git … --help` output
  rather than recalled, so the gap this limit opened with is closed. These write a message: `commit`
  (`-m`, which repeats and concatenates; `-F`; `-t`; `-C`/`--reuse-message`;
  `-c`/`--reedit-message`; `--squash`; `--fixup`), `tag` (`-m`, `-F`), `merge` (`-m`, `-F`),
  `notes add|append|edit` (`-m`, `-F`, `-C`, `-c`) and `stash push|store` (`-m`). `revert`
  and `cherry-pick` have a `-m`, and it is `--mainline` — a parent number, not prose, which
  is the kind of thing a recalled list gets wrong.

  **It stays out anyway, and the reason is calibration.** Measured on `main`:

  - **29 of the last 30 commit messages carry a backtick** (160 of 200), and inside
    `-m "…"` every one of those is live;
  - **all 30 of the last 30 are multi-line**, which a single `-m "…"` cannot produce. The
    spelling that writes them is `-m "$(cat <<'EOF' … EOF)"` — and that line **is itself a
    live `$(`**, while the backticks inside the quoted heredoc are inert.

  So a liveness-keyed guard on `git commit` would refuse the exact form that makes those
  backticks harmless: its trigger would be the prescribed workflow, which is not a
  miscalibrated guard but an inverted one — and that is the argument which deleted the
  clone-commit nudge outright rather than narrowing it (see *What purlis stopped asking*).
  Exempting `$(cat <<'QUOTED')` by name
  would mean the guard deciding which substitutions are *safe* rather than which are *live*,
  and a parser that gets that wrong fails open. `purlis save <message>` writes a commit
  message too, so it is out for the same reason rather than by oversight. `git commit` is therefore a **stated limit, not an open
  question**.

  **What it does not reach, checked rather than assumed.** The guard matches a
  `(tool, noun, verb)` triple, so every route that publishes without spelling one is
  outside it — and the nearest of those is not exotic:

  ```bash
  gh api repos/o/r/issues -f body="`env`"    # ALLOWED — same publish, no noun and verb
  ```

  `gh api` is the REST escape hatch and it writes as well as reads; covering it means
  deciding which invocations write, from `--method` or from `-f`, and that is a surface
  nobody has verified the way the nineteen verbs were. A **user-defined alias**
  (`gh alias set ic 'issue create'`) is the same hole one step further, and so is a program
  name that arrives in a variable (`$GH issue create`). Below those sit the routes any
  guard on argv is blind to and `_leak_reason` already lists: `sh -c '…'`, `eval`, a `curl`
  straight at the API, an interpreter. None of that is a reason to distrust the denial you
  do get — it is why this is a guard against a mistake an agent makes while trying to do
  its job, and not a boundary.

  Unlike the four guards above it, this one is **not gated on there being a control
  plane**. What it refuses is a fact about the shell rather than a policy this plane holds,
  and its remedy is plain `gh`/`glab` usage — the same reason the secret-leak guard is
  ungated.

- **purlis's own text substitution.** The same rule on purlis's own text-taking commands. The guard above covers somebody
  else's tools; these persist prose that this plane commits and pushes, so the same defect
  reaches a public repository by an indirect route:

  ```bash
  purlis persona remember devops "the marker is appended to `pending` each pass"   # DENIED
  purlis persona remember devops "the marker is appended to \`pending\` each pass"  # allowed
  ```

  That is not a constructed example. It happened while a guard review's findings were being
  written up: zsh ran the word, printed `command not found`, spliced its empty output, and
  the saved memory read *"appending to  each pass"* with the word silently gone — into
  `personas/_shared/memory/`, which is committed and pushed.

  **The rows:** `persona remember` and `persona log`, `workspace remember|note|todo|vision`
  (and the `ws` alias), `worktree abandon` (and `wt`), `change create|drop`, and
  `report bug|feature` (`gap` is `feature`'s alias).
  The line for inclusion is the one that keeps `gh pr merge --body` out above: the free text
  has to be required or the primary operand, and what holds it has to be read back as prose.
  So `workspace create --vision` and `workspace snapshot --description` are outside it, where
  the prose is a secondary attribute of creating a thing.

  **The remedy is not the forge guard's, and that took measuring.** Of the 284 committed
  memory bodies on `main`, **221 contain an apostrophe** — and *all nine* of the
  backtick-carrying ones do — so "single-quote it", the obvious answer, fails on exactly the
  text this refuses. **Backslash-escape each backtick** instead: inside double quotes
  `` \` `` is a literal backtick and the apostrophes keep working. The memory commands have
  no file input, so the denial names no flag. And if you *meant* to interpolate a computed value, compute it in a **separate** Bash call
  and pass `"$VAR"` — a parameter expansion is not a substitution, and a shell does not
  re-expand a parameter's value.

  **Why this one is a guard where `git commit` is a limit** is the same question answered by
  two different corpora. 13 of those 284 bodies would meet this guard — **5%**, not the
  87% the issue predicted, and 254 of the 284 predate the working rule that warns against
  the shape, so that is purlis's natural prose. The reason is structural: a commit message
  is rendered as markdown by a forge, so agents write code spans in them, while a memory
  body is read back by `purlis recall` in a terminal, so they write *"the `$(` branch"* as
  words. And **283 of the 284 bodies are single-line**, so none came through the
  `"$(cat <<'EOF' …)"` spelling that makes a backtick inert — a live backtick in a
  single-line double-quoted operand is a command that was going to corrupt its own text.

  **What it does not reach**, on the same terms as the guard above: `python3 -m charter …`
  is covered, but a shell wrapper (`sh -c 'purlis …'`), an alias, and a program name arriving in a variable are
  not — nor is `python3 -mcharter`, a fail-open hole named in the guard rather than closed
  with a short-option parser inside it. It reads the first two words after `purlis`, which
  is exact only because purlis's root parser has no option that takes a value — a test
  asserts that, so if one is ever added the guard is told rather than quietly
  under-reading. Ungated on there being a control plane, for the reason above.

- **A handoff purlis can read, from the chat itself.** A handoff is a dispatch, and what
  consents to one is the dispatch grant, which the app asks you for (see
  [handoff.md](handoff.md), *A handoff is a dispatch*). No harness prompt is part of it, so
  this guard protects none. It refuses what only a tool hook can know or read.

  | Refused | Why |
  | --- | --- |
  | a call from a **sub-agent**: the payload carries `agent_id` | A handoff starts a chat you can see, open and stop, for the chat that asks, and a sub-agent is not a chat: what it found goes back to its chat, which hands it off. Measured on Claude Code 2.1.268 and codex-cli 0.147.0: a sub-agent's Bash call carries `agent_id` and a main-conversation call does not. A harness nobody has measured is not read this way. |
  | a handoff it **cannot read as a command of its own**: a word that reads `purlis` or `handoff` only once the shell has expanded it (`${x:-handoff}`, `{handoff,}`), or that `handoff` matches as a glob (`hando?f`); a no-break space between the two words; a handoff inside a command substitution | purlis reads a command's words and is not a shell, so it cannot see which brief this hands off. A spelling it does read word for word is not refused: a path to purlis, `python3 -m charter`, a `FOO=1` prefix, an `env` wrapper, a quoted or escaped word, two spaces, a line continuation. |
  | a handoff **inside a string or a heredoc a shell runs**, at any level up to the nesting cap: `eval`, or `sh`, `bash`, `zsh`, `dash`, `ksh` with `-c` (alone or in a cluster such as `-lc`), reading a heredoc body (`bash <<'EOF'`), a here-string, a pipe or a process substitution, or the command a `find -exec` runs; and a handoff in a `case` branch or a function body | purlis cannot read the brief there or tell a helper's handoff from the chat's own. A string handed on past the cap is refused unread, as too big to check. The refusal says to run it directly. The refusal says to run it directly. Which heredoc bodies a shell runs is the same answer the leak guard uses, so a brief is never one of them. |
  | a **stdin** other than one quoted heredoc on the handoff's own segment: an unquoted `<<BRIEF`, a pipe, `< file`, `<<<`, a descriptor duplicated onto stdin (`<&3`), no heredoc, two heredocs, a handoff run by `xargs` or `parallel`, or a live `$(…)` anywhere in the call | The new chat is sent exactly the text written in the call, and the dispatch record keeps the same. An unquoted heredoc expands before purlis reads it, a file's or another descriptor's text is not in the call, `xargs` turns what it reads into words of the handoff, and with two heredocs bash hands the command only the last body (GNU bash 3.2.57). `report` is a report back only where the command reads a summary after it: followed by a flag only a handoff takes (`--name`, `--persona`, …), or by nothing but redirections, flags or a bare `--`, it is a handoff into a workspace called `report`, and its brief is judged. |

  **Asking for its help is not a handoff.** `purlis handoff --help`, or `-h`, reads no brief
  and is not refused for lacking a heredoc, where the flag is the bare word right after
  `handoff`, nothing is fed to the command (no heredoc, here-string, file or pipe, and no live
  substitution in the call) and the call holds no other handoff. Every refusal above stands
  in front of it.

  **What it no longer refuses.** An unattended run (`permission_mode: bypassPermissions`):
  whether anybody answers a chat's prompts is the app's own mark on that chat, weighed where
  the handoff is decided ([handoff.md](handoff.md), *A dispatch from an unattended chat*).
  And a spelling for being other than the one a harness rule matched: no rule consents to a
  handoff now. An operator's own `deny` on the handoff glob is still held under every
  spelling, by the rule backstop below; the `ask` `purlis init` used to write is not.

  **What it refuses and never asks about: a rider** (#3785, superseding D-1444-14). A
  Claude Code chat the app starts is handed an `allow` for `purlis dispatch …` and
  `purlis handoff …`. Where a call runs one of them that writes and any other command (a
  compound, a pipe, a line before or after the heredoc, a substitution, a second dispatch),
  the hook denies the call, names the other command and says to run the dispatch in a call of
  its own; where it cannot read the call, it refuses. A function or an alias defined earlier
  in the call is such a command. Alone in its call, a dispatch or a handoff is answered with
  nothing, and so is a call whose every dispatch only looks (`list`, `read`, `wait`, a
  `--help` in a flag position) whatever stands beside it, unless a redirection on the line
  writes a file: the harness's own rules decide that call. Refused too: a handoff that
  carries the hidden `--now`, which pins the time its records are written at for purlis's own
  tests; a redirection on the dispatch's or the handoff's own line that writes a file
  (`> notes.md`; not `2>&1` and not `/dev/null`); and a dispatch whose brief is fed from
  anything but one quoted heredoc on its own line (a pipe, `< file`, `<<<`, an unquoted
  heredoc, none), the shapes a handoff is refused for above. purlis never answers `ask`
  here: a hook's `ask` stops the chat on a prompt in every permission mode, auto mode
  included, and the person is asked only where something new reaches someone new (the
  dispatch grant). On Codex and opencode no allow is handed, so nothing is refused for a
  rider.

  **Text that only mentions a handoff is not one.** A heredoc body a reader takes (`cat > f
  <<'EOF'`), a quoted argument (`grep 'purlis handoff' docs`), an `echo`'s words, and the
  later lines of a quoted string that spans lines (a `git commit -m '…'` message, a
  `python3 -c "…"` script) are data, and are not searched for a handoff. What a shell runs is:
  a `-c` string, `eval`'s words, and a heredoc fed to a shell. Where a multi-line quote closes
  partway along a line, the rest of that line is a command again and is judged as one.

  **Which heredoc bodies A7 searches.** A body is searched when its OWN opener is a shell or an
  interpreter (`bash`, `sh`, `python3`, `perl`, one of those behind `env`/`nohup`, or `ssh`,
  whose remote shell runs it); when purlis cannot resolve the opener to a name
  (`${RUNNER} <<'EOF'`, decided at runtime, or `$(which bash) <<'EOF'`, a word out of a
  substitution); or when an executor stands downstream of the opener **in the same pipeline**,
  since `cat <<'A' | bash` is a script where `cat <<'A'; bash` is not — and that pipeline may go
  on past a substitution the opener stands in, on the line where it closes:
  `echo "$(cat <<'A'`, the body, then `)" | bash` runs the body too. Any other opener hands its
  body on without running it, so the body is data: `git commit -F -`, `tee`, `mail`, `wc`, every
  reader. Each heredoc is judged by its own opener and its own pipeline, so
  `( cat <<'A' > notes.md; bash <<'B' )` searches only the second body — except that when two or
  more heredocs share one `$( … )` and any is a shell's, every body there is searched, because
  bash's ordering inside a substitution does not match the attribution. That reaches exactly
  that shape: a substitution holding ONE heredoc, or only readers, is not covered, and a shell
  can run the handoff in those. Downstream, only a program that can be NAMED counts — an
  unresolvable *opener* is a reason to search, an unresolvable or remote *downstream* member is
  not, so `cat <<'A' | ${RUNNER}`, `cat <<'A' | ssh host` and `( cat <<'A' |& bash )` are
  allowed while a shell runs the handoff. A `<<` inside quotes is
  not an opener at all, while a `<<` inside `$( … )` is one even inside quotes — the spelling
  `git commit -m "$(cat <<'EOF' … EOF)"` depends on that. Inside `"…"` a bare `$` is a literal,
  so `$'` opens nothing there and `grep -v "^$" f` is a filter rather than a quote.

  That scan does **not honour `#` comments**: a `'` or `"` inside one still opens a quote, so
  `echo #' && bash <<'ZZ'` reads the rest of the line as quoted, the real opener is never seen,
  and neither is the handoff in that body.

  An **ANSI-C word** (`$'don\'t'`) is read correctly by that scan, and the shared reader
  decodes it too, as the shell does. A7's own mis-reading of `$'` inside `"…"` erased real
  openers until it was fixed.

  **The brief is data to the secret-leak guard.** The body of a heredoc on the handoff's own
  segment is stdin purlis sends on, never a command the shell runs, so it is skipped the way a
  reader's is. A brief that names `.charter/vaults/…` in prose, holds one apostrophe, or
  opens a line with a reader (`cat .charter/vaults/dev.json would print it, so never run
  that.`) is not refused as a read. Only that body: in `purlis handoff beta && bash <<'EOF'` the body belongs
  to `bash` and is read as commands.

  Gated on a control plane, unlike the two substitution guards above: this is a policy about a
  plane's chats, not a fact about the shell. **Codex** is refused the same handoffs and no
  more: its `codex exec` reports `permission_mode: bypassPermissions` for nearly every run,
  which this guard used to refuse outright and no longer reads. `purlis doctor`'s
  `handoff gate` row says whether the ask rule an older `purlis init` wrote is still in the
  project, and `purlis doctor --fix handoff-rule` removes it.

  **What it does not see, on any harness.** It refuses the shapes of a handoff it can
  recognise and cannot read; it reads a command's words and is not a shell, and a handoff that
  gets past it still reaches the app's decision. A handoff run by an interpreter (`python3 -c`, `node -e`, or
  `os.system` inside a `python3 - <<'PY'` body),
  through a variable, from a script file, behind an expansion that does not leave the word whole
  (`{hand,}off`, `hand${x:-}off`) is not seen.
  Nor is a shell behind a **name purlis cannot know**: `r() { bash; }; r <<'EOF'` defines a
  function and calls it, so the opener reads as `r` and its body is treated as data — the same
  class as an interpreter or a script file. The same rule costs the other direction, which is
  the price of the fail-safe: **when the word that NAMES THE PROGRAM is itself a variable or a
  substitution** purlis cannot name the program and treats that body as something that could
  run, so a brief-shaped body is refused even when the program is an editor or a pager. An
  expansion elsewhere on the line — a redirect target, an argument — does not, in any of the
  three spellings: `( tee ${OUT} <<'EOF' )`, `( tee "$(mktemp)" <<'EOF' )` and
  `( tee "`mktemp`" <<'EOF' )` all name `tee` and are allowed. Measured on
  `( ${EDITOR} <<'EOF' )`, `( ${PAGER} <<'EOF' )`, `( ${GIT} commit -F - <<'EOF' )` and
  `( $(which tee) notes.md <<'EOF' )`. Those are the same shape as `( ${RUNNER} <<'EOF' )`,
  where the variable really is a shell, and the only thing that would separate them is the
  body's content — which A7 must not use, since a brief is indistinguishable from prose naming
  the feature. Spelling the program out avoids the prompt.
  The look inside `eval` and `sh -c` strings reads the call with reader heredoc bodies removed,
  so a body that is NOT a reader's — a `python3 - <<'PY'` or `tee` body, or a
  `git commit -F -` spelling the leak guard does not read as a message — holding a lone `'` (as
  in `don't`) leaves the call unparseable and the look is skipped, so a handoff in a later
  `eval '…'` or `bash -c '…'` is allowed; a `cat` body, a quoted `git commit -F -` message or a
  quoted `gh pr create --body-file -` body is stripped first and costs nothing. Claude Code says the same of its rule:
  a Bash rule "isn't a security boundary around the program"
  ([What a Bash rule doesn't match](https://code.claude.com/docs/en/permissions#bash-rule-limits)).

- **A hand-written state file.** A `Write`, `Edit` or `MultiEdit` into purlis's state
  directory (`.charter/`, or `$PURLIS_HOME`), which holds the persona tool gate's frozen
  ceiling and the persona pointers (`charter hook pretooluse-edit`). The target is resolved
  through links before it is compared. Gated on a control plane.

## Two answers that are not denials

- **The persona tool gate.** When nothing above refused a `Bash` call, purlis asks whether
  the active persona's `tools:` declares the program, and if it does answers `allow`, so the
  harness does not prompt. It never denies; the worst it can do is leave the prompt. It
  declines a command the shell would still rewrite (`$`, `~`, `*`, `;`, `|`, `>` and the
  like), an interpreter or wrapper (`bash`, `python`, `env`, `sudo`, `xargs`, `find`,
  `make`), an argument that names another program, a destructive subcommand, and anything
  that touches purlis's control surface. The ceiling is frozen at `SessionStart`: a session
  that edits its own persona's `tools:` can narrow the grant mid-session, never widen it.
  Gated on a control plane.
- **A dispatch from a sub-agent.** `purlis dispatch` starts a chat of its own for a persona,
  listed under the chat that asked ([handoff.md](handoff.md), *A task for a persona*). A
  harness's sub-agent is not a chat: it runs inside one, with that chat's environment, so the
  app cannot tell its call from the chat's own. The hook can, from the `agent_id` on the call,
  on the harnesses where that was measured to mean a sub-agent (Claude Code and Codex). It
  refuses a Bash command that runs `purlis dispatch` in any segment, a report included; the
  same in every text a shell is handed to run, at any level up to the nesting cap (`bash -c '…'`,
  `sh -c "…"`, `eval …`, one inside another, a here-string, a pipe into a shell, a heredoc fed
  to one, a `find -exec`), a sub-agent's call nested past the cap refused unread; the same
  run through the variable that names purlis's own binary (`$PURLIS_HOOK_BINARY`, under either
  name); and a call of purlis's `dispatch`, `dispatch_list` or `dispatch_report` tool. It tells the sub-agent
  to return what it found to its chat. Gated on a control plane.

  **This refusal is hook-level, and it is advice.** Nothing behind it enforces it: the app
  cannot tell a sub-agent's dispatch from its chat's, so a dispatch the hook does not
  recognise starts. The hook reads a command's words and is not a shell: a dispatch behind a
  variable of the sub-agent's own (`p=purlis; $p dispatch …`), in a script file written in one
  call and run in the next, behind a shell purlis does not name or a remote login, or inside an
  interpreter is not seen. Per harness: Claude Code has both the Bash guard and the tool hook;
  Codex has the Bash guard only, and hands purlis's tools no connection to the app, so the
  tool starts nothing there; **opencode refuses no sub-agent at all**, because which of its
  calls come from one has not been measured. What a sub-agent that gets past reaches is
  exactly what its chat reaches, so a dispatch allowed to a chat is allowed to its sub-agents.

- **A sub-agent named for a persona.** A `Task`/`Agent` call whose `subagent_type` is the
  name of a persona of this project is **refused**, and told the route: `purlis dispatch --to
  <persona>`. A persona runs as its own chat, with its own vault and hosts; a sub-agent runs
  inside the chat that started it and has that chat's. A call with no type, or a type that is
  no persona here (the harness's own helpers, a sub-agent you wrote), is not judged and runs
  as this chat's persona. A call named for a draft persona is told it is a draft instead: a
  dispatch to one is refused too. It is refused in an unattended run too: a refusal asks
  nobody. On
  opencode the `task` tool reaches the same hook; Codex's sub-agents carry no type and purlis
  arms no hook on them, so there is nothing there to refuse ([personas.md](personas.md),
  *Personas are chats, not sub-agents*). Gated on a control plane.

## Where the secret-leak guard stops

purlis's position is **guard rails, not guarantees — a guard against mistakes, not an attacker with shell access
as your user.** The secret-leak guard is worth having because an agent reaching for a vault
file by name is a real and frequent event, and the guard catches those spellings reliably.
It is not a sandbox, and the list above is not a claim of completeness.

**It is defeated by deliberate obfuscation.** One example, so nobody has to guess where the
line is:

```bash
echo $(cat .charter/vaults/x.json)      # DENIED
echo "$(cat .charter/vaults/x.json)"    # ALLOWED — one pair of quotes, and it prints
```

Four rounds of adversarial review have now been run against this guard, and each round's fix
was defeated by the next spelling — `$( … )`, `env -C`, a quoted `)`, a bare `{`, a leading
fd digit. That pattern is the finding. Deciding what a shell will execute, without executing
it, is not winnable in a tokeniser, so the honest move is to say what is open:

- **a quoted command substitution** — the example above, and `` "`cat <vault>`" `` and
  `"$(<vault>)"`. Two command families are the
  exception, and they are an exception for a different reason rather than a fix for this
  one: a `gh`/`glab` command that publishes prose, and a purlis command that persists it,
  are refused whenever a live substitution stands on the line — so
  `gh issue create --body "$(cat <vault>)"` and
  `purlis persona remember <persona> "$(cat <vault>)"` both stop. See *Forge body substitution* and
  *purlis's own text substitution* above. Neither guard looks inside the substitution or
  knows anything about vaults; they refuse the shape. Everywhere else on this page, a quoted
  substitution is still open;
- **any expansion between the guard and `open()`** — globs (`.charter/vault?/x.json`,
  `.charter/*/x.json`), brace expansion (`.charter/{vaults,}/x.json`), `$'\x73'` quoting,
  and a path that arrives in a variable (`V=<vault>; cat $V`). The path check matches text,
  not resolved files;
- **a shell that runs a string** — `sh -c '…'`, `eval`;
- **a vault registered outside `.charter/`**, which the Bash guard does not look up (a
  registry read on every Bash call is a cost the hot path will not carry);
- **anything that reads the file without naming a known reader** — an editor, a language
  runtime, a copy followed by a read of the copy.

There is no second line of defence behind it: nothing scans Bash *output*. What actually
makes a vault not worth reading is keeping the value in a system built for custody and
resolving it on demand, so there is no plaintext on disk for any of the above to print. That
is the control; the hook is the guard rail. `purlis secret exec` hands a value to a command
without anyone reading it ([secrets.md](secrets.md)).

## A line that looks like a secret, in memory or a brief

A second guard reads text rather than commands. These places ask it the same question:

- `purlis save`, of every file it would commit: it holds back the ones that look like they hold a
  secret, and saves the rest;
- `purlis handoff`, before it sends a brief;
- the `PostToolUse` hook, after an edit tool wrote a file the project's save takes. It warns and
  never refuses, names the file, the line and the kind, and reads the save's own rules and the
  allowlist in `HEAD`. It speaks once in a chat of each value in each file, only of what that edit
  added, and before the reminders to record a memory. A check that takes over 3 seconds says
  nothing. Nor is anything said of a file in a workspace's clone or a branch folder, one git
  ignores, or one over 1 MiB, which is left to the save. Memory and refs are read whatever their
  size. Claude Code and opencode report their edits to it. **What opencode's `write` tool replaced
  is not known to the hook**, so that write is judged against `HEAD` alone: a value that was in the
  file before it, unsaved, is warned of as if the write had added it. Codex reports no edits, and
  nothing reads after a shell command: the project's standing finds what those wrote;
- `memory_add`, `persona_remember`, `todo_add` and `todo_done`, before they write: a definite
  finding is refused, and a guess is written with a warning.

The hook and the tools run as `[policy] guards.credential` does: enforced they speak, logged they
leave a line in the chat's enforcement log, off they do nothing.

Each answer is a **kind**, never the text it matched: an AgentMail key, a
JWT, a PEM private key, an AWS access key, or a **credential assignment**, which is a
`password`, `passwd`, `api_key`, `apikey`, `secret` or `token` followed by `:` or `=` and six
non-blank characters. A kind with a format of its own (all but the assignment) is a **definite**
finding, and an assignment is a **guess**.

**What is written like a secret and is none is let through** (ADR 0141):

- hyphenated words behind `sk-`, as a page's name may be (`sk-11-org.md` and longer). A key behind `sk-`
  holds a random run, and is refused;
- a PEM header quoted in prose. A header is a private key when key material follows it, or when
  it ends the text;
- after `token` or `secret`, a plain word, a colour's name or code, or prose
  (`token:"comment"`, `token: rotated every week`). After `password`, `passwd`, `api_key` and
  `apikey` a word is still refused, since people choose words as passwords;
- after any of those names, Markdown's own punctuation (`` `token:`/`password=` ``) and a
  placeholder, which is a form no real value has: `<your password>`, `${NAME}`, `{{ name }}`,
  a row of stars or of `x`, and the marks `UNVERIFIED` and `REDACTED` in capitals. `changeme` and
  `example` are words, so they are refused after `password`.

A value let through does not speak for the next one: where the key after it is `value`, `val`,
`data`, `content` or `text`, that key's value is asked as the first key's
(`token: "none", value: "…"`).

What only hides a secret, on a phone's screen, in the app's log or in a report, still hides all
of these.

**Naming where a credential lives is not a credential assignment.** The brief refusal tells
you to do exactly that, and the rule used to refuse the answer whenever it was one word:
`api_key = vault:forge/api-token` and ``token: `purlis secret get forge token` `` were both
refused as credentials. A value in
one of the four spellings purlis uses is now let through, with at most a quote or backtick
on each side: `vault:<vault>/<key>`, `purlis secret get <vault> <key>`, and the two URIs a
`reference` vault stores, `op://<vault>/<item>/<field>` and `vault://<path>#<field>`. Because that happens in the one classifier, every
place gives the same answer. **The
whole value, to the end of its line, has to be the reference, and its names have to look
like names**. No name may start with a prefix a credential issuer puts on its tokens (`ghp_`,
`github_pat_`, `glpat-`, `sk_live_`, `sk-`, `xoxb-`, `AIza`, `pypi-`, `npm_`, `hf_`, `AKIA`
and the rest of purlis's list of credential prefixes). And all the names together — every vault, key,
item, field and path segment, counted without the scheme or the `/`, `#` and space between
them — come to **at most 32 characters**. The cap is on the total rather than on each name
because a secret can hold a `/`: capped per name, AWS's documented example secret key
written as a `vault://` path split into short segments and passed. So all of these are still
refused:

- a bare `forge/token`, because a secret can contain a slash;
- a token typed into any slot of a reference — `vault:forge/ghp_…`,
  `purlis secret get forge <40 hex>`, `op://<token>/item/field` — by its prefix or by the
  length it adds, which is the accident this rule exists for;
- a secret of more than 32 name characters however it is split across names, including a
  `vault://` path of many short segments;
- a real value beside the reference, glued onto it, or in a second assignment on that line
  or the next;
- prose after the reference on the same line;
- any other spelling, including `$(purlis secret get …)`, `op:/…`, an `op://` with more or
  fewer than three names, and a `vault://` with no `#<field>`.

The four other kinds are checked on the whole text whatever the assignment says:
`vault:forge/xAKIA…` is still an AWS access key. **The length and prefix rule has a ceiling
of its own:** a secret of at most 32 name characters, not counting the `/`, `#` or single
spaces that separate them, that starts with none of those prefixes reads as names and
passes — so a secret holding k separators passes at up to 32 + k characters, and
`vault:<16>/<16>` is a 33-character value that passes. And it costs the other way: an ordinary reference whose names add
up to more than 32 characters, `vault://secret/data/production/payments#stripe_api_key`, is
refused as a credential.

**The name of a variable is not a credential assignment either.** A note that says which
environment variable or vault entry carries a token, `token = DEPLOY_TOKEN` or
`` `password = KEYCLOAK_ADMIN_PASSWORD` ``, holds identifiers and no value, and the rule used
to refuse it: a project could not be saved over a sentence in a persona's memory. A value
whose first word is such a name is now let through, and the line is read on from the end of
the name, so a second assignment on that line or the next is still asked. The name is held as
narrowly as a reference is:

- capitals, digits and underscores only, starting with a capital: two or more words parted by
  single underscores, each of at most 20 characters, at most 64 characters and 4 digits in all,
  and no word a number alone (`S3_ACCESS_KEY` is a name, `ADMIN_PASS_2024` is not);
- one of its words is a word a credential's name carries: `TOKEN`, `SECRET`, `KEY`, `APIKEY`,
  `PASSWORD`, `PASSWD`, `PASSPHRASE`, `PASS`, `PWD`, `PAT`, `CREDENTIAL`, `CREDS`, `AUTH`,
  `BEARER` or `JWT` (the first five also in the plural);
- it starts with none of purlis's credential prefixes as an issuer writes them (`AKIA`, `ASIA`);
- it may be written as a shell writes a variable (`$NAME`, `${NAME}`), in one pair of quotes
  or backticks, with one closing quote or backtick and up to three of `,` `.` `;` `)` after it,
  and then the word ends, at a blank or the end of the text.

So all of these are still refused:

- a run of capitals and digits with no underscore, which is what a key in upper-case hex or
  base32 is, and anything with a lower-case letter in it;
- capitals and underscores with no such word (`SUMMER_2024`, `CHANGE_ME_NOW`), one word
  alone (`PASSWORD`), and a name with a number as one of its words (`PASSWORD_1`);
- a name with something written straight after it (`DEPLOY_TOKEN-x9…`, `DEPLOY_TOKEN:x9…`,
  `${DEPLOY_TOKEN:-x9…}`), and a name that is itself given a value (`DEPLOY_TOKEN = x9…`);
- a value in quotes that holds more than the name;
- a name with what reads as a value in the next word on its line: eight or more characters
  with a letter and a digit among them, or twenty-four or more of the characters a token is
  written in.

It has a ceiling too: a password that is itself capitals and underscores around one of those
words reads as a name and passes, and so does a short word of letters alone written after a
name on the same line. The four other kinds are checked on the whole text as before.

**Where a held-back file is, in the window.** A project's save leaves out each file it flags and
saves the rest. The Saving view names each one: its path, the line, the kind, and what the rule
matched with the value hidden (`token = ********` for an assignment, a masked head for a key), with
**Open the file**, which starts your editor there, and **Not a secret** for each value. The Inbox
has an entry for each file, and the title bar names the file of a key. No value is sent to the
window.

## When a guard is wrong

Every guard is eventually wrong about something, and the response a design invites at that
moment is the response it gets. So this is written down rather than left to be discovered.

**A guard's family can be set to `log` or `off` by the project, and only a person can make it
so** (rulings Q308, Q308a; ADR 0125, reversing charter#370). The project's committed `[policy]`
says how each family of refusals runs (`docs/policy.md`). What #370 guarded against still holds,
another way:

- a committed change that loosens a family reaches nobody's chats until that person presses
  Accept in the window, on the text the window showed them, and the acceptance is sealed on their
  machine by the app;
- a chat's write or commit of `[policy]` is refused, and nothing a chat puts in its environment
  or names as its plane loosens anything: a hook asks the app, and runs every family enforced
  where the app does not answer;
- some refusals stand outside the policy: a chat changing its own policy, the kill switch, and a
  grader's lock bundles.

**Or run the command yourself.** The guards are `PreToolUse` hooks on
the harness's tools — they govern what an agent does with your authority inside a session.
Your own shell is on the other side of that boundary and always was. Open a terminal and run
it. Nothing is being worked around: the rule never applied to you.

Some guards name a narrower move first, and it is usually the one you want:

- **Forge body substitution** — `--body-file <path>`, or `--body-file -` with a quoted
  heredoc. This one is rarely wrong about the shape and often wrong about the intent: the
  body you meant is exactly the body you get, and it is the shorter line to type anyway.
- **purlis's own text substitution** — backslash-escape each backtick, which is one
  character and leaves the apostrophes in your prose working.
- **Release floor** — re-run the step **attended**. This is a mode, and it is yours to set.
- **One credential** — `purlis git-policy --apply` configures every clone for the token
  transport, which is what most denials of it are actually asking for.
- **Plane-root history wipe** — `purlis save`. The guard is measuring commits that exist
  nowhere else; push them and it stops firing, on that command and every other one.
- **A handoff purlis cannot read** — spell it
  `purlis handoff --name "<task>" <workspace> <<'BRIEF'`, at the start of its own command,
  from the chat itself. A sub-agent's call is answered by returning
  what the sub-agent found to its chat, which can hand it off. Your own terminal is the
  override here too, and it does something different: outside the app, the command opens
  nothing and says to open purlis ([handoff.md](handoff.md)).

**A refusal the chat can fix itself does not send it to you** (#3830, the operator's ruling of
2026-10-29). Where the refusal already names the exact shape to retry — a dispatch, handoff or
commit beside another command ("in a call of its own"), a live substitution in a forge's or
purlis's own text, a commit that skips the hooks, a handoff's brief, and `git add` or `git
commit` in a branch folder — it ends with that shape, and not with the note above that says
to run it yourself in your own terminal, so a chat in a loop corrects its own call instead of
stopping on you. Every other refusal keeps the note. Your terminal is still the override for
all of them.

**If a guard is wrong about you *every time*, that is not an override problem.** It means
purlis is holding a policy your organisation does not — an org that mandates signed
commits, say. Switching the guard off locally hides that; the fix belongs in the rule.
[Open an issue](https://github.com/purlis/purlis/issues).

**The thing that is not an override**, named here so nobody finds it by accident and
believes they found the switch: removing purlis's hooks from `.claude/settings.json`, or
disabling the plugin. That takes out every guard, the briefing and every log together,
because one of them was wrong once. It is an uninstall.

## What is not injected, and not counted

`SessionStart` briefs the session (see *What this version answers*), but not with the brief
of a handed-off chat that reopened empty. `UserPromptSubmit` injects the commitment gate
and nothing else of its own: no persona roster (`routing:` is retired — work for another
persona goes to a chat of its own, by dispatch), no placement advice, and no "control plane updated" note — a chat
running on instructions that changed after it started is marked on its sidebar row in the window
instead. The skill log is kept; nothing writes the dispatch log (a handoff's row is retired, #1457);
no
hook logs a sub-agent call, keeps a tally of routing advice, or writes a trace of verdicts.

## When a hook fails

A reporting hook swallows its failures, for the reason above: nothing purlis draws is worth
wedging a session over.

**A denial is the exception, and it is load-bearing.** A guard refuses by printing one JSON
object on stdout, so a hook that cannot write has said nothing, and a `PreToolUse` hook that
says nothing is an *allow*. Deciding is still allowed to fail: a payload purlis cannot parse
is judged as an empty command, and no guard fires on that (a payload that has not arrived in
time is refused instead: *When a hook runs out of time*, below). Refusing is not allowed to fail.
When the verdict is deny and the write fails, the process exits **2** with the reason on
stderr, which is the harness's other refusal channel; every other non-zero status is a
non-blocking error and the tool call goes ahead. The verdict is flushed inside the guard, so
"the harness did not get this" can still become a refusal.

**There is no version skew to report.** The plugin, the hooks it declares and the binary
they call ship in one bundle and move together when the app updates.

## When a hook runs out of time

A harness gives every hook a timeout, and what it does when a `PreToolUse` hook reaches it is
the harness's choice. Read from each harness's own source and changelog (2026-10-06):

| Harness | Timeout when none is set | The timeout purlis sets | When it passes |
| --- | --- | --- | --- |
| Claude Code (2.1.291) | 10 minutes for a tool hook (60 seconds before 2.1.3) | 10 s on `Bash`, 5 s on the other guards | the hook is cancelled (`hook_cancelled`, `timedOut: true`), which is not a block: **the tool call runs** |
| Codex (0.147.0) | 600 seconds (`timeout`, in seconds) | the same, through `-c hooks.PreToolUse=…` | the run is marked failed and the hook killed; only a block stops the call, so **the tool call runs** |
| opencode (1.18) | none: a plugin's `tool.execute.before` is awaited for as long as it takes | the same, enforced by purlis's own plugin | purlis's plugin kills the hook and **refuses the call**; a hook opencode itself waited on for ever would hold the call for ever |

So a guard that is still reading when the harness gives up is an allow on two of the three.
purlis never lets it come to that:

- **Every `PreToolUse` hook decides within its budget**, counted from the moment purlis's
  `hook` entry point starts: reading its payload, then every guard and gate it runs, on a thread
  with a deep stack. The Read, Edit and dispatch hooks have two seconds, well inside their
  five-second timeout and far more than an ordinary command takes. **The Bash hook has five**,
  half of its ten-second timeout: it is the only hook that merges, and a merge waits on the
  session host to take it, which reads who is asking and then the answer, each for at most 1.5 s.
- **`purlis report` is never held up by the guard** (#7542): a Bash call that is purlis's own
  `report` command and nothing else (`purlis report`, then words of letters, digits and
  `._/:=@+,-`, one space apart and none before or after) is let through with no ask of the
  session host and no network. A quote, `$`, `;`, `&`, `|`, a redirection, a substitution, a
  newline, a tab or a doubled space anywhere in the line sends it through the whole guard, so
  `purlis report; gh pr merge 1` is judged as the merge it holds. So does a report that is filed
  (`--yes`, `-y`) or that reads a file (`--from-file`, `--stdin`): those keep their consent
  rules (`purlis report *--yes*`) and the person's own rules.
- **A hook that is not a guard is never waited on for its whole timeout either** (#10297).
  Claude Code discards what a hook that timed out had printed, and warns the person. Such a
  hook's timeout is fifteen seconds, and it ends by itself before that: what `sessionstart` and
  `userpromptsubmit` ask the app shares 2.5 s of waiting, after which the chat is told what is on
  disk (reports and messages) and what was not asked is the next turn's. The app is always told,
  after that, what the turn was handed. A report the app does not take in a quarter of a second
  goes to the chat's spool.
- **The budget starts when `hook` does, not when the process does.** What comes before it,
  starting the process, is outside it, and on macOS the first run of a binary just installed or
  updated can wait seconds while the system assesses it. Nothing inside the process can bound
  that wait, so on Claude Code and Codex a call made in those first seconds after an update may
  still meet the harness's timeout.
- **A decision not made in time is a refusal**: exit 2, with one sentence on stderr — purlis
  could not check the call in time because the check ran out of its time limit (a busy machine
  can cause it), so try again (#6962). A line of several commands is told to run them one at a
  time; a single program call is told there is nothing to split (#7542). **A merge the hook was
  still waiting on the app to take** is not a timeout: it is told the merge is held for the
  person's press of Merge in Asks, and to carry on, never to retry or split it. The
  words for a command too long or too deeply nested belong to the caps below, never to time.
  A payload that has not all arrived within the budget is refused the same way; it is never
  judged as an empty command.
- **Before any guard reads a command, three caps are checked**, each in one pass, and a command
  past one is refused with a sentence saying to split it:
  - its size, 128 KB: an ASCII pull request body at a forge's largest (65,536 characters) is
    under 70 KB in a heredoc, while a body in a script of several bytes a character is not,
    and goes in a file instead (`--body-file`);
  - how deeply its substitutions nest, 8: the deepest any real commit message measured reaches
    is 3. A string a guard derives from the command and reads in turn (heredocs taken out, a
    quoted body, a shell's `-c` script) is held to the same cap, and a reading that meets one
    nested deeper refuses the call rather than deciding on part of it;
  - how many wrapper programs (`env`, `nice`, `eval`, a shell's `-c`, …) stand in front of one
    program, 64, counted where a program stands, so prose that names them is never counted.

  These keep every guard's cost in proportion to the command's length, and a test holds the
  whole verdict on the slowest shapes known, at the largest size and the deepest nesting
  allowed, well inside the budget. The budget is the backstop behind them for any shape that
  is slow anyway.

The remedy for either refusal is the one it names: split the command, or put the long text in a
file and pass the file (`--body-file`, `git commit -F`).
