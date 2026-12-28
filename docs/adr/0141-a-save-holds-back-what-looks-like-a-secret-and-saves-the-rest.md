# A save holds back what looks like a secret and saves the rest

Status: **accepted** (2026-12-26) by the operator, in a grilling session of two rounds (Q1 to Q13).
It replaces two parts of
[ADR 0051](0051-the-app-saves-the-plane-and-each-repo-by-a-mode-the-project-declares.md): that a
save refuses whole when its secret scan finds something, and that the project's save has no
allowlist. It also changes what `purlis save --pull` does with unsaved work. It leans on
[ADR 0074](0074-a-chats-git-runs-charters-hooks-through-its-environment.md) for the commit scan
and its allowlist. Nothing here changes code; the build is its tickets, under milestone M34.
Epic #10573.
Amendments are files of their own, in [`0141/`](0141/).

Amendments are files of their own, in [`0141/`](0141/).

## Where purlis is today

- **One finding stops the whole save.** Every other changed file waits with it, and auto-save
  stays blocked until a person rewords a line or commits from a terminal.
- **Two scans, one allowlist.** A chat's commit and a save's push read the allowlist as `HEAD` has
  it, and a chat's own push reads the remote's copy (ADR 0074). The save's own scan reads none, so
  an entry the person committed still leaves the save refused.
- **The scan guesses, and guesses wrong.** It has refused design tokens in a bundled page, a link
  whose name starts with `sk-`, a quoted PEM header, and prose about credentials (#3221).
- **The warning comes late.** A chat is told as it writes only for a memory or ref written with
  its edit tools. purlis's own memory and todo tools, and every other file, wait for the save.
- **A large file is committed unread.** Outside memory, refs and artifacts, a file over 10 MiB is
  committed without a scan, and named.
- **`purlis save --pull` leaves incoming commits out** when there is unsaved work, so it takes two
  runs.

## The decision

### Saving

1. **A save holds back the files its scan flags, and saves everything else.** A held file keeps
   its content on disk and is not left staged. The save says how many it held back, and names
   each by path, line and kind, never by value. Auto-save keeps running.
2. **A credential already in a commit still blocks the push.** Holding a file back cannot take it
   out of history.
3. **A save's scan, its push, the standing and the write-time check read the allowlist as `HEAD`
   has it**, as the commit scan does. A chat's own `pre-push` keeps reading the remote's copy
   (ADR 0074), unchanged. There is still no switch that turns the save's scan off.
4. **A save takes a change to the allowlist only from the person's own press.** Any other change
   to that file is held back and named. The person may also commit it from their own terminal.
5. **A new file over 10 MiB is held back, not committed unread.** The person chooses to ignore it
   or include it. A file git already tracks keeps saving, and is named as unread as it is now.
   purlis does not guess at caches by folder name, so a cache of many small files is still saved.
6. **The person's `purlis save --pull` and Save button commit, bring the remote in, then push, in
   one run.** On a conflict the commit stays, the project is not touched, and Resolve is offered.
   A chat's save is unchanged: one the app makes for a chat still brings in no remote commits, and
   its `--pull` stays refused
   ([ADR 0067, amended 2026-11-06](0067/2026-11-06-the-project-root-s-git-is-the-app-s.md)).
7. **Incoming commits that change a held file wait, and purlis names the file.** purlis never
   overwrites or merges into a held file. Other incoming commits come in.

### What counts as a secret

8. **The rules are narrowed, each with a test for the false positive and one for a real secret
   that is still caught:**
   - an `sk-` key needs a random-looking run after the prefix, not hyphenated words;
   - a PEM header needs key material after it;
   - after a `token` or `secret` key, a plain word, a colour name, prose, Markdown punctuation or
     a placeholder is not a credential;
   - a `password` key stays strict about words, since a weak password is one. Markdown
     punctuation and placeholders alone are let through there too.
9. **A finding is definite or a guess.** Definite is a key format: a provider's token prefix, an
   AWS key, a private key with its material. A guess is a named key and a value. The two differ
   in how loudly they are said and in what purlis's own tools refuse, never in whether a save
   holds the file back.

### As it is written

10. **An edit tool's write is checked straight after it, and the chat is warned, never refused.**
    It covers every file a save would take, in every harness that reports its edits to purlis. A
    file over 1 MiB is left to the save, to keep the hook fast. The warning follows the
    project's `guards.credential` policy family, as the credential scans on commit and push do.
    The `secrets` family is about vault values.
11. **What a shell command or anything else writes is found by the standing**, which already reads
    each changed file. It tells the person, not a chat: purlis cannot reliably say which chat
    wrote a file.
12. **`memory_add`, `persona_remember` and the todo tools refuse a definite finding and warn on a
    guess.**
13. **purlis never moves a value to a vault by itself.** A wrong guess would rewrite someone's
    text, and a real credential is already in the chat's transcript. The warning says to store it
    in a vault and to revoke it.

### What the person sees

14. **A held file's Notice offers *Not a secret*.** It adds an entry for that one value in that
    one file, by fingerprint, commits the entry as the person's act, and saves the file. A
    definite finding asks once more first. A chat can neither press it nor add an entry.
    Whole-path entries stay valid, and purlis does not suggest one for a credential.
    [`docs/plane-format.md`](../plane-format.md) says today that purlis never writes the
    allowlist. The build changes that line first, to say that purlis writes it only on the
    person's *Not a secret* press.
15. **Only a definite finding turns the title bar red and alerts at once.** A guess is said
    calmly, with one Inbox entry per file and no repeat.
16. **Pressing Resolve shows at once** that it is working, then the files in conflict and the next
    step. If the remote moves while it is open, purlis rebuilds the resolve folder where nothing
    in it was edited; otherwise it keeps the work and says it is out of date. One left open for a
    day gets one Inbox entry.
17. **A sandboxed chat's refused save says why**: a `!` line runs with the chat's permissions, and
    the Save button does the whole job. Putting `purlis` on `PATH` is offered once at first run
    and kept in Settings. The password dialog never opens unasked.

## Alternatives rejected

- **Refuse the whole save, with better words.** One wrong guess still stops everyone's work.
- **Refuse a chat's write.** A guess would stop real work, and the value is in the transcript by
  then anyway.
- **Scan after every shell command.** It slows every command for what the standing finds anyway.
- **An inline allow marker** (#3221). A chat could write one. An allowlist entry is the person's,
  in one reviewed file.
- **Only narrow the rules.** A shape rule will always guess wrong somewhere, so the person needs a
  way to say so.

## What it costs

- A held file stays as unsaved work until someone settles it, and a memory index can briefly list
  a memory teammates do not have yet.
- The narrower rules miss some weak secrets, such as a plain word after a `token` key.
- A mistaken *Not a secret* commits the value.
- Holding back applies to saves only. The commit scan still refuses a chat's own commit whole.
