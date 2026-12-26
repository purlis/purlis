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

- **`off`**: the check does not run.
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
`gh pr merge` and `glab mr merge`, but never auto-merge, below) goes through unless it may delete
a head that is not the chat's (next), and `log` writes one line to the chat's enforcement log (the
chat and the repo, never the request); under `enforce` it is still a held act the window asks you
about. **A merge that may delete a head the chat does not own is held for your press** under `log`
and `off` too (#7848; ADR 0128, amended 2026-12-05). The route reads the pull request's head from
the forge first, and holds the merge when either of these is true:

- the forge may delete the head once merged (GitHub's *Automatically delete head branches*,
  GitLab's merge request flags, or the merge itself asking to remove the source branch), and the
  chat did not push the head itself, nor did a task it dispatched, running or ended (its direct
  parent only: same workspace and persona, on the branch purlis cut for the task, after the
  task's push through the route; #9745);
- the forge does not say whether it will delete the head, and the head is not the chat's, or its
  task's, as above.

A head the chat owns is carried only at the tip the forge says now, and only when the merge is
pinned to that very tip. So on a repo with *Automatically delete head branches* on, a chat's
merge of another chat's pull request waits for your press, and so does one of its grandchild's.
**A chat may merge the pull request of a task it dispatched that is still running**, and the forge
then deletes the branch under the task; it still can't push to that branch until the task has
ended. Under `log` and `off`, the answer a chat gets to a merge held by these rules names the one
that held it. A chat that itself runs on a runner or an SSH host has every merge held for your
press, whatever `guards.merge` says; a task may run on either and its parent on this machine
merges it. A merge of the chat's own head, or of a head the forge says it keeps
(and the merge does not ask it to delete), goes through as before. **A merge or an enqueue goes
through only pinned to its head**: the REST merge names its `sha` (a JSON string, and on GitHub in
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

## Merges by lineage

**Being built (#10500). Until the issue beside a rule below closes, what runs is the `guards.merge`
rule under [Templates](#templates).**
The decision is ADR 0128, amended 2026-12-26; the words (*head owner*, *vouch*, *above*, *step*) are
in `CONTEXT.md`.

| Part | Runs today? |
|---|---|
| The record of vouches, and `purlis doctor` on one it can't read | yes |
| `lineage = "deny"` and the causes [below](#when-lineage-is-denied) | yes |
| A chat can't write, commit or accept `[merge_lineage]` | yes |
| The `vouch` tool | no: #10645 |
| Every carried merge is by the head owner or a chat above it, on a repository that keeps head branches too | no: #10651 |
| Every carried merge needs a *ready* vouch | no: #10660, #10661 |
| No merge into a branch another chat's record holds | no: #10663 |
| The log line and the Update for each carried merge | no: #10657, #10662, #10664 |
| A task waits on its request | no: #10659 |
| No `jump`, merge trains, pushes to a queued head | no: #10668, #10669, #10670 |
| `[merge_lineage] reach = "any"` | no: read, and acted on nowhere until #10671 |
| `purlis worktree give` | no: #10674 |

### What a merge without your press needs

Under `log` and `off`, once you have opted in to merges, purlis carries a chat's merge or enqueue
only where all of these hold, whether or not the forge deletes the head afterwards:

1. **It is pinned** to the head the forge reports now.
2. **The head has a head owner, and the merging chat is that chat or one above it**, on this
   machine. A head you or a colleague pushed, or a branch a chat has by your Allow, has no head
   owner, so its merge is always yours.
3. **It is vouched for**: a *ready* vouch at that very commit, no chat's standing *not ready* there,
   and the request's base unchanged since. The vouching chat is above the head owner, or in another
   lineage, and never pushed to the branch. This covers a chat's merge of its own head.
4. **For a chat above the head owner**: lineage is allowed, every dispatch record between the two
   reads, the branch is one purlis cut for that lineage, and on GitLab the project is known to have
   no merge train.
5. **It goes into no branch another chat's record holds**, it does not set `jump`, and a chat above
   the head owner does not ask GitLab to delete the source branch.

**What changes for a project that lets merges through today:** a chat's merge of its own head needs
a vouch, where it went through before; and on a repository that keeps head branches a merge needs
both the lineage condition and a vouch, where any chat could merge any request before. These reach
every such project with the update, and every running chat from its next call.

purlis checks the vouch, not CI: whether checks must be green is the forge's to say.

### Refused or held

- **Refused, and nobody is asked:** a merge that isn't pinned, sets `jump` or asks for a delete that
  isn't its own; and one with no *ready* vouch, with a vouch for an earlier head, with a standing
  *not ready*, or whose base changed. The chat is told which, and who may vouch.
- **Held for your press, with the rule named:** no head owner, or a merging chat that isn't above it;
  further down than the key allows; a chat on a runner or a native host; lineage denied; a base
  another chat holds; a merge train; and a record of vouches or an enforcement log purlis can't use.
- **One exception.** A chat you started yourself that merges its own head has no chat above it to
  vouch. With no vouch, its merge is held for your press, not refused. A standing *not ready* still
  refuses it.

### How far down: `[merge_lineage]`

```toml
[merge_lineage]
reach = "any"          # absent: one step
```

| `guards.merge` for this chat | Lineage | Its own head | A head below it | Giving a branch |
|---|---|---|---|---|
| `enforce`, or no accepted opt-in | either | held | held | refused |
| `log` or `off` | denied | carried if vouched | held | refused |
| `log` or `off` | allowed | carried if vouched | carried if vouched, one step down only | refused |
| `log` or `off`, and `reach = "any"` | allowed | carried if vouched | carried if vouched, any step within a fixed number | allowed |

The key is top-level, not under `[policy]`, and counts only where it is committed at the plane root's
`HEAD` and you pressed **Accept** for it. Once you have, every chat of the project has it from its next
call. Taking it out holds at once. It never lifts a chat that `guards.merge` holds, and never
widens who may push. No template and no first-run step writes it, and a chat can't.
[`docs/plane-format.md`](plane-format.md#policy--which-of-purliss-refusals-run) records the table.

### When lineage is denied

`[policy] lineage` is allowed unless one of these holds. This is the one list of them, and it runs
today:

- the project's committed file says `lineage = "deny"`, or your local settings file does;
- an administrator's policy says `sandbox.lineage: false`, or is one purlis refuses to read;
- `lineage` is neither `"allow"` nor `"deny"`, `[policy]` is not a table, or it holds another key or
  value purlis can't read, in the committed file or the local one;
- either file is not TOML;
- git can't read the plane root's `HEAD`, or the committed file in it;
- the project allows it again after a denial, and that waits for your **Accept**;
- this machine's acceptance does not hold, so everything is strict.

Denied, a chat merges only heads it owns. It changes nothing about who may vouch, so a vouch from
the asking chat still counts.

### What is recorded

**The log line** (#10657) is the lasting record. The forge route writes one to the merging chat's
enforcement log before it sends each merge it carries, in every mode, `off` included. Beside the
time, rule, family, chat and host, it names:

| Field | What it holds |
|---|---|
| `request` | the request's number |
| `head` | the full commit id the merge is pinned to |
| `voucher` | the vouching chat's id; absent where there is none |
| `ending` | on a second line, once the forge answers: `merged`, `queued`, `refused <reason>` or `no answer` |

It never holds a title, a path, a body or a value. **A merge whose line can't be written is not
carried**: it is held, and so is one whose chat's log is full. **Would have blocked** counts each
merge once.

**The Update** (#10662), *Merged without your press*, under **Mine** in the Inbox, says which chat
merged or queued which request at which commit, who pushed it and which chat vouched for it. An
ending that comes later, such as a queue's, is a second Update (#10664).

### Giving a branch

**Not built yet (#10674).** With `reach = "any"`, `purlis worktree give <folder> --to <chat>` moves a
branch from its head owner, which has ended, to a running task started on that branch. Only a chat
above both may give. The receiver alone pushes there afterwards. A give is recorded in the
enforcement log and as an Update, *Branch given*, and one whose line can't be written is refused.

## Where the window shows it

- **A chat's pane head** says the template and how many families are set apart from it (`team
  +2`); its tooltip says the whole policy. A narrow pane drops it first.
- **Settings › Project › Policy** lists the template, each family set apart and how your chats
  run it now (stricter where a lock, a family not wired yet or a loosening that waits for your
  Accept holds it), the families an administrator locks, and Accept for a loosening. Its
  **Would have blocked** count is every chat's enforcement log, and opens it: the newest lines,
  by rule, family, chat and the `host:port` a rule was about. A line that is not as purlis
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
- **A chat cannot change `[policy]`, nor the top-level `[merge_lineage]`.** Its write of the settings
  file is refused, and so is its commit of a change to either table. A branch folder's copy of the
  file is never read.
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
