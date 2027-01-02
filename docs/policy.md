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
refused it, or did not answer. It says which chat merged, who pushed the head and which chat vouched
for it. The log has the same on a second line, which closes the first (#10662). One the forge queued
has a second update and a last line, and one with no ending gets it as the project next opens
([below](#what-comes-after-the-forges-first-answer)). Where purlis can't keep
updates on this machine, the merge waits for your press. Turning auto-merge
off and leaving the queue merge nothing: `log` writes a line of them, the chat and the repo, and
`off` none. **A merge of a head that is not the chat's is held for your press** under `log` and `off`
too, whether the forge deletes the head once merged or keeps it (#7848, #10651; ADR 0128, amended
2026-12-05). The route reads the pull request's head from the forge first, and carries the merge
only when all of these are true:

- the merge is pinned to the head the forge has now;
- the chat pushed that head itself through its route, or a task it dispatched did, running or
  ended (one step below it only: same workspace and persona, on the branch purlis cut for the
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

So a chat's merge of another chat's pull request waits for your press, and so does one of a task
two steps below it. **A chat may merge the pull request of a task it dispatched that is still
running**, and the forge
then deletes the branch under the task; it still can't push to that branch until the task has
ended. Under `log` and `off`, the answer a chat gets to a merge held by these rules names the one
that held it. A chat that itself runs on a runner or an SSH host has every merge held for your
press, whatever `guards.merge` says; a task may run on either, and the chat that
dispatched it, on this machine, merges it. **A merge or an enqueue goes through only pinned to its
head**: the REST merge names its `sha` (a JSON string, and on GitHub in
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

## A task chat opens no issue

```toml
[policy]
guards.issues = "enforce"   # or "log"; "off" when absent, under every template
```

Chats started for a task tend to file what they notice. With this key a **task chat** cannot open
an issue on the forge: it is told to put the finding in its report, and the chat that asked
decides what to file.

- **What is refused.** A new issue sent through the chat's forge route: REST `POST issues` on
  GitHub and GitLab, and a GraphQL document with a `createIssue` mutation, so `gh issue create`,
  `glab issue create`, `gh api` and a script alike. Transfers, clones, moves and imports, which
  also make an issue, are not carried for any chat, whatever this key says.
- **What is not.** Commenting on, editing, labelling, linking, ticking and closing an issue that
  exists.
- **Who counts.** A chat a dispatch started as a task, one you started from a chat's tab included,
  whether or not the chat that asked is still open. A handoff a task opened counts too. A chat you
  started, and a handoff of yours, do not. **What purlis's records don't show counts as a task**:
  a chat they hold no record of, a handoff whose asker is not named or no longer kept, and a
  handoff whose asker has ended and was itself started by a dispatch (the kept record does not say
  which kind). A finished task you reopen as an ordinary chat is yours.
- **`log`** refuses nothing and writes one line per new issue a task chat opens.
- **Turning it down** from `enforce` is a loosening and waits for your press. A task also keeps
  what the chat that asked for it ran under.
- **Where what you accepted is kept but no longer reads**, this key is not turned on by that: every
  other family is enforced, and this one follows what can still be read.
- **A value purlis can't read** for this key is `enforce`. A settings file that is not TOML says
  nothing of it, and what you last accepted holds.
- **Set the key only once every purlis that opens the project has it.** An older one that reads
  `[policy]` takes a key it doesn't know for a mistake and runs the project as `strict`, dropping
  the project's other overrides. That machine keeps `strict` as what you accepted, so it stays
  after the key is gone or purlis is updated, until you press Accept on the looser policy.

**What it does not stop.** It is a guard on purlis's forge route, so it does not see a bot or CI
that opens an issue, a forge call that does not pass the route (a token a persona's tool is given,
your own terminal), **a chat on an SSH host that holds its own forge sign-in** (that host's route
has neither your accepted policy nor the dispatch records, so it carries the new issue), or an issue opened on the forge's website,
from a browser chat included. A GraphQL document is refused whole when any operation in it creates
an issue.

## Merges by lineage

**Being built (#10500).** What runs today is the `guards.merge` rule under [Templates](#templates).
The rest of this section is the whole rule, and the table says which parts are in. The decision is
ADR 0128, amended 2026-12-26; the words (*head owner*, *vouch*, *above*, *step*) are in `CONTEXT.md`.

| Part | Runs today? |
|---|---|
| Every carried merge is pinned, and by the head owner or the chat that dispatched it, on a repository that keeps head branches too | yes (#10651) |
| The log line and the Update for each carried merge, and the hold where either can't be kept | yes (#10657, #10662) |
| A second Update for an ending that comes later, and an ending for a merge that has none | yes (#10664) |
| A held merge says its rule, who pushed the head and what chats said of it | yes (#10656) |
| The `vouch` tool, its record and its comment on the request | yes (#10645, #10648) |
| Every carried merge needs a *ready* vouch | yes (#10660, #10661) |
| No merge into a branch another chat's record holds | yes (#10663) |
| `lineage = "deny"` and the causes [below](#when-lineage-is-denied) | yes |
| A task waits on its request | yes (#10659) |
| No `jump` or `skip_merge_train`, and no source-branch delete asked by a chat above | yes (#10668) |
| No merge by a chat above on a GitLab project that has a merge train, or may have one | yes (#10669) |
| No push to a queued head, and word of a *not ready* said after it was queued | yes (#10670) |
| A chat can't write, commit or accept `[merge_lineage]` | yes (#10506) |
| `[merge_lineage] reach = "any"` | no: the merge rule for it is built, but the key is off in every build until #10671 is done |
| `purlis worktree give` | no: #10674 |

### What a merge without your press needs

Under `log` and `off`, once you have opted in to merges, purlis carries a chat's merge or enqueue
only where these hold, whether or not the forge deletes the head afterwards. **One marked *Not built
yet* is not checked today**, so a merge that fails only that one is carried:

1. **It is pinned** to the head the forge reports now.
2. **The head has a head owner, and the merging chat is that chat or one above it**, on this
   machine; today, only one step above (#10671 brings the rest). A head you or a colleague pushed, or a branch a chat has by your Allow, has no head
   owner, so its merge is always yours.
3. **It is vouched for** (#10660): a *ready* vouch at that very commit, no chat's standing *not
   ready* there, and the request's base unchanged since. The vouching chat is above the head owner,
   or in another lineage, never pushed to the branch, and is still open. This covers a chat's merge
   of its own head.
4. **For a chat above the head owner**: lineage is allowed, every dispatch record between the two
   reads, and the branch is one purlis cut for that lineage. On GitLab, the project is also known to
   have no merge train (#10669): GitLab says so, or the instance is a Community Edition, which has
   none. A chat's merge of a head it pushed itself is exempt, and purlis doesn't ask. **On GitLab
   before 19.1 that merge may go past the train**: there, the merge call merges at once.
5. **It goes into no branch another chat's record holds**, one of its own tasks' included. A
   protected or integration base keeps the rule it had, whoever pushed it.
6. **It asks for no more than the merge** (#10668): it does not set `jump`, or GitLab's
   `skip_merge_train`, on the chat's own head too, and a chat above the head owner does not ask
   GitLab to delete the source branch, the branch of a task that has ended included. A chat's merge
   of a head it pushed may. A request that GitLab already deletes the branch of is carried: only
   what the merge itself asks is read.

**What changes for a project that lets merges through:** on a repository that keeps head branches, a
merge needs the lineage condition, where any chat could merge any request before (in since #10651).
Every carried merge needs a vouch too, a chat's merge of its own head included (in since #10660).
Each reaches every such project with the update that brings it, and every running chat from
its next call.

purlis never checks CI: whether checks must be green is the
forge's to say.

### Refused or held

- **Refused, and nobody is asked:** a merge that isn't pinned, or that turns on auto-merge.
  - One with no *ready* vouch, with a vouch for an earlier head, with a standing *not ready*, or
    whose base changed (#10660). The chat is told which, and who may vouch where a vouch would do.
  - One that sets `jump` or `skip_merge_train`, or that asks GitLab to delete a branch
    another chat pushed (#10668). The chat is told to send it again without that.
- **Held for your press, with the rule named:**
  - a merge pinned to a commit that isn't the forge's head now. You are asked only about a pin that
    is the head, so the chat has to pin the new one;
  - a head purlis can't read from the forge;
  - a head with no head owner, a fork's, one whose own branch is protected (or whose protection purlis
    can't read), or one that moved since the push purlis recorded;
  - a merging chat that isn't above the head owner, or is more than one step above;
  - a chat on a runner or a native host;
  - lineage denied;
  - a record of pushes purlis can't read;
  - a record of vouches purlis can't read (#10660);
  - an enforcement log or Inbox updates purlis can't write;
  - an enqueue, where purlis can't first write the request to its list of those in a merge queue
    (#11202), while a chat's push to the request's branch is on its way to the forge (#11212), or
    from a chat of an earlier opening of a project since opened again (#11229);
  - a base another chat's record holds, or whose record purlis can't read (#10663);
  - on GitLab, a merge by a chat above the head owner where the project has a merge train, or GitLab
    doesn't say whether it has one, or doesn't answer in time (#10669).
- **One exception** (#10661): a chat you started yourself that merges its own head has no chat above
  it to vouch. With no vouch, its merge is held for your press, not refused. A standing *not ready*
  still refuses it.

### How far down: `[merge_lineage]`

**Not in force yet (#10671):** the merge rule follows the key, but every build keeps the key off, so
today every chat has the reach of one step, and there is nothing to accept. A merge from further
above is held, and says that is why.

```toml
[merge_lineage]
reach = "any"          # absent: one step
```

What runs today, with the key or without it:

| `guards.merge` for this chat | Lineage | Its own head | A head below it |
|---|---|---|---|
| `enforce`, or no accepted opt-in | either | held | held |
| `log` or `off` | denied | carried if vouched | held |
| `log` or `off` | allowed | carried if vouched | carried if vouched, one step down only |

What will run once the key (#10671) and the give (#10674) are built:

| `guards.merge` for this chat | Lineage | Its own head | A head below it | Giving a branch |
|---|---|---|---|---|
| `enforce`, or no accepted opt-in | either | held | held | refused |
| `log` or `off` | denied | carried if vouched | held | refused |
| `log` or `off` | allowed | carried if vouched | carried if vouched, one step down only | refused |
| `log` or `off`, and `reach = "any"` | allowed | carried if vouched | *not built yet:* carried if vouched, any step within a fixed number | *not built yet:* allowed |

*Not built yet (#10671):* the key will count only where it is committed at the plane root's `HEAD` and
you pressed **Accept** for it. Every chat of the project will then have it from its next call, and
taking it out will hold at once. It will never lift a chat that `guards.merge` holds, nor widen who
may push.

The key is top-level, not under `[policy]`. No template and no first-run step writes it, and a chat
can't, which holds today (#10506).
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
the asking chat still counts (#10660).

### What is recorded

**The log line** (#10657). The forge route writes one to the merging chat's enforcement log before it
sends each merge it carries, in every mode, `off` included. Beside the time, rule, family, chat and
repo, it names:

| Field | What it holds |
|---|---|
| `request` | the request's number |
| `head` | the full commit id the merge is pinned to |
| `voucher` | the vouching chat's id; absent in a line written before a merge needed a vouch (#10660) |
| `pushed_by` | the id of the chat that pushed the head, where the record has one (#10664) |
| `ending` | on a second line, once the forge answers: `merged`, `queued`, `refused <reason>` or `no answer`; and on a last line, for a queued one, `merged` or `left the queue` |

It never holds a title, a path on this machine or a body; a refusal's reason is the forge's own,
cut to one short line. **Would have blocked** counts each merge once.

**The Update** (#10662), *Merged without your press*, is under **Mine** in the Inbox, in every mode.
It is written from the forge's first answer:

| The forge | The Update says |
|---|---|
| merged it | "`<chat>` merged request N of `<repo>` at `<commit>` without your press. `<task>` pushed it." |
| queued it | "`<chat>` put request N of `<repo>` at `<commit>` in the merge queue without your press. `<task>` pushed it." |
| refused it | "`<chat>` sent the merge of request N of `<repo>` at `<commit>` without your press, and the forge refused it: `<reason>`." |
| did not answer | "`<chat>` sent the merge of request N of `<repo>` at `<commit>` without your press, and the forge did not answer. It may have merged." |

`<chat>` is the chat that merged, and `<task>` the one that pushed the head, which is the merging chat
itself where it merges its own. A chat purlis has no name for reads "A chat purlis does not know".
`<repo>` is the owner and the repo (`acme/app`), without the forge's host, and `<commit>` the first 12
characters of the commit id; the log line has it whole.

The first two end "`<task>` pushed it; the chat `<vouching chat>` vouched for it." (#10660)

**A merge that can't be recorded is not carried.** It is held for your press where its log line can't
be written, where the chat's log is full (10,000 lines), and where purlis can't write this machine's
Inbox updates. The chat is told which.

#### What comes after the forge's first answer

A queued merge that later merges or leaves the queue is a second Update, and a last line in the
log; the first Update stays as it was (#10664). Where the request merged at another commit than
the one carried, the second Update says so. Where it left the queue, the chat that queued it and
the chat that pushed the head are each told once.

While a request is in a merge queue, purlis refuses a chat's push to its branch from the queued
head, and an update-branch or rebase of it: "Leave the queue first, then push again in a minute."
(#10670) It holds until purlis next reads the queue, up to a minute after the request leaves. Where
the forge no longer says whether the request is queued, you can let it go in the window. Where
purlis can't read its own list of queued requests, a push to a branch with an open request waits,
and so does a chat's change of any request's base (#11212). The chat is told which file to have you
repair.

A chat can say *not ready* of a request that is already queued. It can still merge, so the chat that
queued it is told, and you get another Update: "Request N of `<repo>`, queued at `<commit>` by
`<chat>`, was said not ready after it was queued. It can still merge." (#10670) One your own press
queued gets you the same Update, without the chat, listed as **Check a merge** (#11212).

A merge purlis has no ending for, as when it quit before the answer, is read once from the forge
when the project next opens, and gets its ending then. A read that fails is tried again at the
next open. A line older than a day is left without one.

### Giving a branch

**Not built yet (#10674)**; the record's own line for a give is defined and read (#10658), and nothing
writes one. With `reach = "any"`, `purlis worktree give <folder> --to <chat>` moves a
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
