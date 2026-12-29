# Which of purlis's refusals run: `[policy]`

purlis can refuse a chat many things: a branch move in the plane root, an unattended publish, a
merge, a commit with a credential in it, a read of a vault. Which of these run is the project's
choice, in its committed settings file (`purlis.toml`, or `charter.toml` on a project that still
has that name), under `[policy]` (rulings Q308, Q308a and Q308b;
[ADR 0125](adr/0125-blocks-are-off-by-default-and-opt-in-per-family.md)).

```toml
[policy]
template = "team"          # open, watch, hold, team or strict; watch when absent
guards.release = "log"     # one family, apart from the template
```

## Modes

- **`off`**: the check does not run. A merge carried without you still has its line in the log
  ([below](#templates)).
- **`log`**: the check runs and allows. Nobody is shown anything; one quiet line in the chat's
  enforcement log (`.purlis/app/enforcement/<chat>.jsonl`) names the rule, the family, the chat
  and the host, never the command, a path or a value.
- **`enforce`**: the refusal, as purlis has always made it.

## Templates

| Template | What runs | Sandbox (a committed `[sandbox] mode` overrides it) |
|---|---|---|
| `open` | nothing | none |
| `watch` (the default) | everything logs; `secrets`, `vaults`, `guards.credential` and `trust` are enforced | the floor |
| `hold` | `watch`, and `guards.merge` enforced | the floor |
| `team` | `guards.merge`, `guards.release`, `guards.save`, `guards.credential`, `secrets`, `vaults` and the families Q308b added enforced; the rest log | the full sandbox |
| `strict` | everything enforced: purlis before Q308 | as `[sandbox]` says |

The families, and what each covers, are listed in
[`docs/plane-format.md`](plane-format.md#policy--which-of-purliss-refusals-run). In this release
the git, merge, release, save and credential guards, `secrets`, the sandbox level, `network`,
`ports` (off or enforce only), `dispatch` (a pair nothing covers starts with no grant) and `asks`
(a host and a folder are answered Allow; a socket only under `off`) switch, and so do the nine
families ruling Q308b added (`guards.forge`, `guards.shape`, `guards.plane`, `mode`, `tools`,
`trust`, `runners`, `consents` and `limits`; under `limits = "log"` a limit is counted, not
applied, up to an administrator's ceiling where there is one); every other family is a key already
and stays enforced until it is wired. Which choke point switches each, and the family of every
decision purlis makes about a chat, are in
[`docs/policy-inventory-families.md`](policy-inventory-families.md). One key decides a sandbox
rule: `secrets.credential_files = "enforce"` holds your SSH keys and forge and cloud credential
files from chats at the floor too, as `team` and `strict` do; the full sandbox always holds them
(ADR 0067 §5 class 6, Q325). Your own denies hold in every mode, `open` included: a dispatch never,
a host you kept blocked, and your harness's ask and deny rules for a program, behind which a Bash
guard that fails to answer refuses the call. Where the sandbox is on, a Bash guard that fails to
answer refuses the call too, since it judges the sandbox's own rules (Q327).

**`guards.merge` is honoured by the forge route as by the hook, once you opt in.** The route
forwards a merge only where your committed `[policy]` names `guards.merge` itself, or a template
other than the default `watch` (`open`); with no `[policy]`, or `watch` and no `guards.merge` key,
it holds every merge for your press, though the hook runs `watch` as `log`. Under `log` or `off` a chat's
merge through its own forge route (REST, GraphQL, the merge queue and GitLab's merge, and so
`gh pr merge` and `glab mr merge`, but never auto-merge, below) goes through only where the
head is the chat's, or its task's (next); under `enforce` it is still a held act the window asks you
about. **Every merge carried this way has its line in the chat's enforcement log before it is
sent**, under `off` too: the chat, the repo, the request's number and the commit (#10657). Where
the line cannot be written, or the log is full, the merge waits for your press. **What the forge
answered is an update in your Inbox**, "Merged without your press": the forge merged it, queued it,
refused it, or did not answer. It says which chat merged, who pushed the head and who vouched for
it. The log has the same on a second line, which closes the first (#10662). Where purlis can't keep
updates on this machine, the merge waits for your press. Turning auto-merge
off and leaving the queue merge nothing: `log` writes a line of them, the chat and the repo, and
`off` none. **A merge of a head that is not the chat's is held for your press** under `log` and `off`
too, whether the forge deletes the head once merged or keeps it (#7848, #10651; ADR 0128, amended
2026-12-05). The route reads the pull request's head from the forge first, and carries the merge
only when all of these are true:

- the merge is pinned to the head the forge has now;
- the chat pushed that head itself through its route, or a task it dispatched did, running or
  ended (its direct parent only: same workspace and persona, on the branch purlis cut for the
  task; #9745). A task you dispatched from the chat's tab is not the chat's, and with
  `lineage = "deny"` only the chat's own heads are;
- the branch has not moved since that push, and purlis's record of it reads;
- the head is a branch of the same repo that neither purlis nor the forge protects.

**Then the merge needs a *ready* vouch at that commit** (#10660), the chat's own head included: one
given with the `vouch` tool by a chat above the one that pushed the head, or by one in another
lineage, that is still open. Without one the merge is refused, nobody is asked, and the chat is told
who can vouch. A chat's *not ready* refuses it too, until a new head is pushed. Two cases still wait
for your press: the head of a chat you started yourself, since no chat is above it (#10661), and a
record of vouches purlis can't read, which `purlis doctor` names. A project copied with its files
shares the original's vouches on the same machine, so a *not ready* said in one holds the merge in
the other.

So a head you or a colleague pushed, or one the chat may push only by your Allow, always waits for
you. The same read names the request's number and the branch it merges into. A merge whose read does
not say them, or is not answered within 10 seconds, is held, whoever owns the head.

So a chat's merge of another chat's pull request waits for your press, and so does one of its
grandchild's. **A chat may merge the pull request of a task it dispatched that is still running**, and the forge
then deletes the branch under the task; it still can't push to that branch until the task has
ended. Under `log` and `off`, the answer a chat gets to a merge held by these rules names the one
that held it. A chat that itself runs on a runner or an SSH host has every merge held for your
press, whatever `guards.merge` says; a task may run on either and its parent on this machine
merges it. **A merge or an enqueue goes through only pinned to its head**: the REST merge names its `sha` (a JSON string, and on GitHub in
a JSON body, as `gh api -X PUT …/merge -f sha=<head>` sends it), GraphQL's `mergePullRequest` and
`enqueuePullRequest` their `expectedHeadOid` (`gh pr merge --match-head-commit <sha>`), GitLab's
merge its `sha`, each a whole commit id of 40 or 64 hex digits. The pin is read from the bytes the
forge is sent. One that is not pinned never goes through: in every mode it falls back to the hold,
since the forge, or the queue, would merge whatever the head is when it reads it (#8712, #8716).
**The hold asks you only about a pinned merge or enqueue** (#9070): a GraphQL one with no
`expectedHeadOid` (GitLab: `sha`) is refused, nobody is asked, and the chat is told how to add
the pin (`gh pr merge --match-head-commit <sha>` for a merge; for an enqueue, `gh api graphql`
with `enqueuePullRequest`, its `pullRequestId` and `expectedHeadOid`). The Ask keeps the pin, and
is raised only while the pull request is at that head. If a push moves the head after it is
raised, the Ask is put away, not asked again at the new head, and the chat asks again pinned to
the new head once it has reviewed it. So your Merge press lands the commit the chat named, never
a push that came after it (ADR 0128, amended 2026-12-05). A GraphQL pin counts only as the
mutation's one `input` argument naming it once at its top level: a repeated `input`, another
argument beside it, or a pin nested deeper is no pin (#8766). **Auto-merge is held in every
mode** (#8766): GitHub's `enablePullRequestAutoMerge`, GitLab's merge when the pipeline succeeds
(`merge_when_pipeline_succeeds` or `auto_merge` set on the merge) and a GitLab accept that sets a
merge strategy are refused, with the hold's reason and nobody asked, under `log` and `off` as
under `enforce`, pinned or not: the forge checks a pin only when auto-merge is turned on, so it
would merge a head pushed later, and your press merges at once. Turning auto-merge off goes
through. Only a repo your chat's own run
recorded, a branch merge, a tag, a release, a ruleset and the repository's administration stay
refused, an administrator's lock keeps the family enforced, and a policy purlis cannot read is
`enforce` (ADR 0128, amended 2026-11-22).

**The names of purlis's own sockets are held at every floor, whatever `ports` says.** A chat in
the sandbox can neither move nor link `hooks.sock`, `slots.sock`, `purlisd*.sock`,
`purlis-crash-*.sock`, the app's single-instance socket, or the folders holding purlis's server
sockets and pool forwards (`purlis-serve`, `engine-links`), so a socket moved while `ports` is
enforced is not reached after a `ports = "off"` you press. The same rule stops a chat **creating
any file with one of those names anywhere** (a file called `hooks.sock`, `slots.sock` or
`purlisd*.sock`): purlis's own test suite, run inside a chat, cannot make them either.
**Any folder named `purlis-serve` or `engine-links`, wherever it is, becomes unwritable to chats**
(nothing in it can be made, moved or removed), your own among them: name yours otherwise.

That call is decided **when the chat starts**, from the rules its harness will read (the
project's, and yours in the `CLAUDE_CONFIG_DIR` its profile sets). A deny rule you add mid-chat
holds a dead Bash guard closed from the next start, not before, and a settings layer reached
only through a folder the chat `cd`s into later is not counted at the start: under `open` or
`log` that window is accepted, so that `open` stays open (Q327, #7155).

**A profile or harness declaration nobody approved still asks** under every template but `open`
(Q329). Only `open`, or your own pressed `trust = "off"` or `"log"`, lets one start
unapproved, and then its chat's tab says so as it starts.

## Where the window shows it

- **A chat's pane head** says the template and how many families are set apart from it (`team
  +2`); its tooltip says the whole policy. A narrow pane drops it first.
- **Settings › Project › Policy** lists the template, each family set apart and how your chats
  run it now (stricter where a lock, a family not wired yet or a loosening that waits for your
  Accept holds it), the families an administrator locks, and Accept for a loosening. Its
  **Would have blocked** count is every chat's enforcement log, and opens it: the newest lines,
  by rule, family, chat and the `host:port` a rule was about. A merge carried without you is
  listed by its request, repo and commit, with what became of it, and counted once, under `off` too. A line that is not as purlis
  writes it (an unknown rule, a host that is no `host:port`, another chat's) is left out and
  counted apart. A forge route refusal (#7779) is a line of `guards.forge` too, whatever the
  family's mode: its rule names its kind and act (`forge.no-action`, `forge.no-action.<floor
  act>`, `forge.not-allowed.<act>`), never its path, body or a number. A chat refused in a
  loop is counted once a minute for each rule and `host:port`.
- **Where this machine's acceptance does not hold**, every family is enforced: the pane head says
  `strict`, Settings says why and offers the Accept that seals it again, and nothing says
  `watch` is the default.
- **The move to `watch`** is announced once on each machine, in the first project that names no
  template, and never while the acceptance does not hold.

The window only says the policy; the app resolves it, as below.

## Who can change it

- **Only a committed change counts**: the file is read as it stands at the plane root's `HEAD`.
  Where git cannot read `HEAD` or the file's content in time, the plane's `.git` does not read,
  or the repository has no commit yet, the project runs `strict`, never the working tree's file.
  That is not kept as what you accepted: once git reads it again, the project runs as before.
- **A tightening applies at once**, to every chat, from its next tool call.
- **A loosening waits for your press.** The window names each family the project now runs looser
  than you accepted, with **Accept**, which accepts exactly what it showed you: if the committed
  file, your local file or an administrator's lock changed since, nothing is accepted. Until you
  press it, your chats keep what you accepted before. What you accepted is kept on this machine,
  sealed by purlis's app; a chat can neither press Accept nor write it.
- **Only the app decides.** A hook or a command a chat runs asks the app, and refuses as `strict`
  does where the app does not answer.
- **A chat cannot change `[policy]`.** Its write of the settings file is refused, and so is its
  commit of a change to the table. A branch folder's copy of the file is never read.
- **Your local settings file can only make a family stricter.**
- **An administrator's lock wins.** `/etc/purlis/policy.json`'s `enforcement` list names families
  that are always enforced on that machine, and its other locks keep their own families enforced.
  A lock on `guards.git` also holds `guards.plane`, which took over the plane root's branch and
  reset guards (A3, A3b) from it.
- **A value purlis cannot read never loosens anything**: an unknown template is `strict`, an
  unknown mode is `enforce`, and the window says which.

## When a guard is wrong about your case

Set its family to `log` in `[policy]`, commit it, and press Accept in the window; every chat
of the project running then follows it from its next step: its hook, the policy a task it
dispatches starts with, and its forge route's `guards.merge`. Its sandbox stays as it started
until you restart it. If purlis itself restarts before the chat does, the chat goes back to what
it started under until its own restart. Or run the command yourself, in your own terminal: these guards
bound what an agent does with your authority, never what you do.
