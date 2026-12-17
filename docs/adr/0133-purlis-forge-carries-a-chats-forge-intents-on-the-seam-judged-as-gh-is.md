# `purlis forge` carries a chat's forge intents on the seam, judged as `gh` is

**Proposed 2026-12-04** for the person's acceptance, drafted for B1 (#8907) of the epic
"Verified forge and `purlis forge`" (#8825, spec r3, §8 and §9). It merges only after phase A's
review (#8846), whose findings may change it. It records rulings already made and does not
reopen them:

- **The design's rulings Q1 to Q6** (2026-12-03, `design-forge-for-chats.md` v2): phase B is
  `purlis forge ci`, phase C is PR and issue reads at parity and then writes; steer first, and
  refuse a covered `gh` intent once it reaches parity; GitLab bodies for every shared operation
  from phase B; manual CI starts are held acts.
- **ADR 0128 as amended on 2026-12-04**
  ([held CI starts, deployments on the floor and retired `gh` intents](0128/2026-12-04-held-ci-starts-deployments-on-the-floor-and-retired-gh-intents.md),
  #8865): a listed workflow on the chat's own branch dispatches unheld and every other dispatch is
  held; GitLab's job `play` and pipeline create are held with every variable shown; deployments
  are on the floor, read and written; a covered `gh` intent is retired by a refusal in code, keyed
  on `context.via`.
- **The steward's reconciliations of 2026-12-03 and 2026-12-04**, accepted by the person: no new
  layer; one MCP tool, `forge_ci`, with a verb argument (the person, 2026-12-04); the covered
  `gh run view --log` and its kin get a hint and nothing is held; the CLI transport gets no
  real-forge check.

It builds on [ADR 0070](0070-a-forge-is-one-seam-with-a-native-client-per-forge-and-gh-and-glab-are-its-fallback.md)
(the seam, its transports and its contract suite) and
[ADR 0128](0128-your-sign-in-brokered-one-approach-for-every-forge.md) (the route that brokers
the person's sign-in for a chat, its judge, its held acts and its floor). Usage rows are
`work-handoff/forge-usage-2026-12-03.md`'s; GitLab shares are the second machine's 1,809 `glab`
calls; the mapping is `forge-matrix-2026-12-03.md`'s §7.

## Where purlis is

- **Chats reach the forge through `gh` and `glab`.** Of 33,069 measured forge calls, CI reads are
  42.5%. The seam (`crates/purlis-core/src/forge/backend.rs`) answers only checks
  (`Requests::checks_at`), annotations (`Requests::annotations`) and one CI word per branch
  (`Requests::ci_word`). Job logs (9.6% of calls, 337 chats), run reads (8.0%) and run lists
  (5.1%) have no method.
- **`gh` does CI reads badly for an agent.** `gh run view --log` prints the whole log; a chat
  then greps it, or pages it, or reads it again. Waiting on checks is a shell loop around
  `gh pr checks`, and those loops are most of row 1's 5,204 calls.
- **Every chat request is already judged per HTTP request.** The route
  (`forge/proxy/policy.rs`, `ChatPolicy::decide`) decides on the method, the canonical path and
  the parsed GraphQL, default-deny, with the mapping table and Cedar actions of ADR 0128's
  amendment of 2026-11-27. `gh` reaches it through a socket purlis opened; `glab` and `git` reach
  it through the chat's proxy.
- **Agents do not adopt a tool by themselves.** purlis's one forge MCP tool, `forge_milestones`,
  was called 3 times against 33k `gh` calls.

## The decision

**A chat's CI work gets a purlis command, `purlis forge ci <verb>`, and one MCP tool, `forge_ci`.
Each verb is an operation of the forge seam, named by its intent, with a body for GitHub and for
GitLab. It is sent as HTTP requests the seam builds, and each request is decided by the same
judge as the same request from `gh`. The command and the tool forward to the app and never run a
forge CLI. A chat is steered to them first; a covered `gh` intent is refused only once it has
reached parity and been adopted.**

### 1. No new layer: it extends the seam

`purlis forge` is a surface over `forge/backend.rs`, not a second client.

- **A shared area trait, `Ci`, joins `ForgeBackend`** with B's shared operations (section 4).
  It follows ADR 0070 §1: no default bodies, neutral types, a `Caller` on every call, the forge's
  own ids inside `ForgeRef`. `checks_at`, `annotations` and `ci_word` stay where they are, and
  `ci checks` calls them.
- **Native operations live in per-forge traits outside `ForgeBackend`**: `GithubCi` (dispatch)
  and `GitlabCi` (`play`, pipeline create). Only that forge's backend implements one. A native
  verb asked of the other forge is refused (section 3), never compiled into a stub.
- **ADR 0070 §1's "no area trait has default method bodies" is restated as it is.** Four
  defaults exist (`Requests::reviews`, `changes`, `commits_between` and
  `WorkItems::milestone_progress`), and #8647 was a default-body bug. They are moved to explicit
  `NotYetBuilt` bodies in phase C, when their nouns come through `purlis forge`; `Ci` has none.
- **The surface is an explicit operation list**, the table in section 4, not a reflection of the
  traits. A method on the seam is not a verb until a row names it. `held.rs`'s acts stay
  reachable only from a person's press.

### 2. The surface: `purlis forge <noun> <verb>`, and one MCP tool

- **The command** is `purlis forge ci <verb> [args]`. Its default output is a short text form for
  a reader; `--json` prints the envelope (section 5). The repo is the clone's own, or
  `--repo <host>/<path>` for another recorded repo.
- **The MCP tool** is one: `forge_ci`, with a required `verb` (an enum of section 4's verbs) and
  that verb's arguments. It answers the same envelope. Phase C's nouns are a later decision
  (open point 1).
- **Neither runs a forge CLI.** The `purlis` process a chat runs, and the MCP server a chat's
  harness runs, are part of the chat (ADR 0067 §2). They forward the operation to the app over
  the connection `purlis` commands already use, and the app runs it. The `Caller` is built in
  the app from that connection: a chat principal, never taken from the arguments (ADR 0070 §4).
- **Files come back to the chat's side.** `ci artifacts --download` and `ci log --save` stream
  the bytes back to the forwarding process, which writes them where the chat asked. The write is
  the chat's own, inside its sandbox; the app never writes to a path a chat chose.

### 3. Operations are named by intent; a host that cannot do one refuses and names the fallback

An operation is **shared** when both forges document a way to reach the same outcome, and the
answer says which way was taken (`took`, section 5). It is **native** when only one forge has it.
A bridge the seam already makes stays (draft by title prefix, failed jobs for annotations,
pipelines at a sha for checks). **An operation is never emulated by a different outcome:** a host
that cannot do it refuses, with one of five codes, and names what to do instead.

| Code | When | The answer names |
|---|---|---|
| `native-elsewhere` | the intent exists on this host under another verb (a GitHub `ci dispatch` asked of GitLab) | the equivalent `purlis forge` command **on this host**, written out |
| `not-on-host` | the host's kind, tier or version is **known** to lack it (`Reason::NotOnThisForge`, `NeedsTier`, `HostTooOld` from a known tier) | the fallback ADR 0070 §2's `Fallback` gives, or `HumanClick` |
| `tier-unknown` | the tier or version is not readable by this account (`Support::Unknown`) | nothing up front: the operation is tried, and the answer reports what the forge did |
| `not-yet` | a purlis gap (`Reason::NotYetBuilt`) | the ticket, and the `gh` or `glab` command that still works |
| `never` | the fixed forge floor, or a never-list item of the design | why, and the purlis path if there is one (`purlis worktree push` for a ref write) |

- **Capability answers come only for recorded repos.** An unrecorded repo and a missing one get
  the same refusal, and no text the chat chose is echoed in it.
- **A refusal of the route is not one of these codes.** A request the judge refuses, or holds,
  comes back with the route's own words (ADR 0128 §10) and `verdict: refused` or
  `verdict: held`. The five codes say what the seam or the host cannot do; the route says what
  the chat may not do.

### 4. Phase B's operations, by measured usage

Shares are of the 33,069 GitHub-dominated calls; GitLab shares are of the second machine's
`glab` calls. `{o}/{r}` is a GitHub repo, `{p}` a GitLab project id. Reads have no Cedar action
(ADR 0128, 2026-11-27, §1).

**Shared.**

| Verb | Row | Share | Chats | GitHub request(s) | GitLab request(s) | Cedar action | Held |
|---|---|---:|---:|---|---|---|---|
| `ci checks <pr\|sha>` (`--annotations` for a failed check's) | 1, 16 | 15.7%, 1.6% | 377, 84 | `GET repos/{o}/{r}/pulls/{n}` (the head), `GET …/commits/{sha}/check-runs`, `GET …/commits/{sha}/status`; `GET …/check-runs/{id}/annotations` | `GET projects/{p}/merge_requests/{iid}` (the head), `GET …/merge_requests/{iid}/pipelines`, `GET …/pipelines?sha=`, `GET …/pipelines/{id}/jobs` (failed jobs for annotations) | none | no |
| `ci wait <pr\|sha>` (`--required`, `--timeout`) | 27 | 0.4% | 60 | `ci checks`'s requests, polled with `If-None-Match` | the same, polled | none | no |
| `ci log <job>` (failing steps; `--full`) | 4 | 9.6% (GitLab 5.3%) | 337 | `GET …/actions/jobs/{id}` (the steps), `GET …/actions/jobs/{id}/logs` (a redirect to CI storage) | `GET projects/{p}/jobs/{id}`, `GET …/jobs/{id}/trace` | none | no |
| `ci run <id>` (with its jobs) | 5 | 8.0% (GitLab, with runs: 28.2%) | 246 | `GET …/actions/runs/{id}`, `GET …/actions/runs/{id}/jobs` | `GET projects/{p}/pipelines/{id}`, `GET …/pipelines/{id}/jobs`, `GET …/pipelines/{id}/bridges` | none | no |
| `ci runs` (`--branch`, `--sha`, `--workflow`, `--status`) | 6 | 5.1% | 220 | `GET …/actions/runs?branch=&head_sha=&status=`, or `GET …/actions/workflows/{file}/runs` | `GET projects/{p}/pipelines?ref=&sha=&status=` (`--workflow` is `not-on-host`) | none | no |
| `ci artifacts <run>` (`--download <name>`) | 20 | 1.0% | 72 | `GET …/actions/runs/{id}/artifacts`, `GET …/actions/artifacts/{id}/zip` | `GET projects/{p}/pipelines/{id}/jobs` (each job's archive), `GET …/jobs/{id}/artifacts` | none | no |
| `ci rerun <run> [--failed]` | 22 | 0.8% | 89 | `POST …/actions/runs/{id}/rerun-failed-jobs`, or `POST …/actions/runs/{id}/rerun` | `--failed`: `POST projects/{p}/pipelines/{id}/retry`; without it, open point 3 | `ci.rerun` | no |

**Native.**

| Verb | Forge | Row | Share | Request | Cedar action | Held |
|---|---|---|---:|---|---|---|
| `ci dispatch <workflow> --ref <branch> [--input k=v]` | GitHub | 38 | 0.1% (11 chats) | `POST …/actions/workflows/{file}/dispatches` | `ci.dispatch` | no for a listed workflow on the chat's own branch (ADR 0128, 2026-12-01); every other dispatch is held |
| `ci play <job> [--variable k=v]` | GitLab | machine 2 | 4.2% of `glab` | `POST projects/{p}/jobs/{id}/play` | none: held | always, every variable shown |
| `ci pipeline create --ref <branch> [--variable k=v] [--input k=v]` | GitLab | 38 | — | `POST projects/{p}/pipeline` | none: held | always, every variable and input shown |

On the other forge each native verb is `native-elsewhere` and names its counterpart:
`ci dispatch` on GitLab names `ci pipeline create`; `ci play` on GitHub names `ci dispatch`.

**Out of phase B:** `ci.approve` and every deployment read or write (the floor: ADR 0128 as
amended 2026-12-04, ruling 4; `never`); a single job's retry and every cancel (M81, #7783);
`ci.workflows` (row 42, 0.1%).

**What some verbs do beyond `gh`:**

- **`ci log`** answers the failing steps only, by default: GitHub's job steps with a failed
  conclusion, cut from the log by its step groups (`##[group]`), and GitLab's failed sections
  (`section_start` / `section_end`). A log without markers comes back as its tail, with
  `truncated: true` and how much was cut. GitHub serves a log only once the job is complete; a
  running GitLab job's trace comes back as far as it goes, with `native_status: running`. A log
  may print secrets that masking missed: it reaches the chat as `gh`'s does, and no further.
- **`ci wait`** replaces polling loops. It polls `ci checks`'s requests with ETags (a `304` costs
  no budget, ADR 0070 §6), at the interval FW-4's budget gives a foreground call, until every
  check (or every required one) is done or `--timeout` passes. Its exit status is the five
  states of `checks::Ci`: `passed` 0, `failed` 1, `running` (timed out) 2, `not-run` 3,
  `unknown` 4.
- **`ci artifacts --download`** files are untrusted. An archive is unpacked only on request, and
  then refuses an absolute path, a `..`, a link and a size over the cap. Nothing is run or opened.
- **`ci rerun`** says in `took` what the forge will do: GitHub re-runs at the original merge ref,
  so a fix that has landed on the base since is not picked up; GitLab's `retry` also retries the
  pipeline's cancelled jobs.

### 5. The answer envelope

Every verb answers one envelope, as JSON with `--json` (always from MCP), and as a few lines of
text otherwise:

- **`verdict`**: `done`, `refused` (the five codes of section 3, or the route's refusal) or
  `held` (waiting on, or answered by, the person's press).
- **`refs`**: typed references, never a bare integer: `pr #12`, `mr !12`, `run 123`, `job 456`,
  `pipeline #9`, `artifact 789`, `sha <40 hex>`. Each carries the id the forge's API takes; its
  text is written the way the forge's own pages write it.
- **`took`**: what the forge actually did, when it is not the plain intent (`failed-steps`,
  `same-merge`, `retry-also-cancelled`, `pipelines-at-sha`).
- **`native_status`**: the forge's own word beside the neutral one (`manual`, `action_required`,
  `stale`, `waiting_for_resource`), because matrix 7.2 has no one-to-one map.
- **`truncated`**: whether anything was cut, and how much.
- **`native`**: forge-only detail that has no neutral field (GitHub's `run_attempt`, GitLab's
  `source`).

A chat's text never reaches the envelope's own words: a refusal or a `took` is drawn from the
request the seam built and the forge's answer.

### 6. One judge

**Every request a verb sends is decided by `ChatPolicy::decide`**, the judge a `gh` request from
the same chat meets, on the same chat's policy. There is no second list:

- The Cedar actions come from the route's one mapping table (`forge/proxy/operations.rs`,
  `Target::Forge`, on `m75-policy` until M75 lands; ADR 0128, 2026-11-27, §2, #7039 and
  #8778). A request may span several
  actions, and one refusal refuses it. Reads have none.
- A verb that sends several requests sends its reads first and stops at the first one refused or
  held; the answer names it.
- Held acts go to the person's press exactly as the route's do, and the command or tool waits for
  the answer. With nobody there it says *Held: nobody is here to approve it.*
- **The verdict-parity test** sends each operation's requests through `purlis forge` and through
  `gh`'s path, and expects the same verdict, until the intent is retired (section 8). After that
  the `gh` side expects the retirement refusal.

### 7. `context.via`

`context.via` says how a request reached the route: `cli:gh` (on the `gh` socket), `cli:glab`
(through the chat's proxy to a GitLab host, whichever program sent it) or `purlis-forge` (from
the app, for a `purlis forge` verb).

- **The host sets it**, from where the request arrived. It is never read from a header, a body,
  an argument or anything else the chat sends.
- It is carried on the route's request context and on every audit row the route writes, so the
  adoption read-out (B12) counts from the audit and not from transcripts.
- **It decides one thing:** the retirement refusal of section 8. It is not in Cedar's context, so
  no policy can make `gh` and `purlis forge` differ; that is what lets the parity test expect the
  same verdict (open point 2).

### 8. Steer first, then retire an intent in code

- **Steer.** A skill teaches `purlis forge ci` (B11). When a chat runs a covered `gh` or `glab`
  CI command (`gh run view --log` and `--log-failed`, `gh run view`, `gh run list`,
  `gh run download`, `gh run rerun`, `gh pr checks --watch`, `glab ci trace`, and their
  `gh api` forms), the toolgate adds a hint naming the `purlis forge` command. **Nothing is held
  or refused for it.** (The spec's "held `gh run view --log`" is replaced by this.)
- **Measure.** Two weeks after the steer lands, B12 reads, per intent, the share of calls that
  came through `purlis forge`, from the audit's `via`.
- **Retire.** At 80% or more, B13 refuses that intent when it arrives by `cli:gh` or `cli:glab`:
  one refusal in code per intent, covering every request shape of the intent (`gh run view --log`
  and `GET …/actions/jobs/{id}/logs` alike), with ADR 0128 §10's teaching message naming the
  `purlis forge` command for the request it refused. It is not a Cedar rule. Under 50%, the
  intent's verb is rethought, not enforced.

### 9. GitLab, and the contract suite

- **Every shared verb ships with its GitLab body** in the same PR (ruling Q3), with a contract
  case on both forges (ADR 0070 §7), a fake-forge scenario (#8825 §3) and a live case (B10).
  GitLab-native verbs beyond `play` and pipeline create come by usage. A GitLab GraphQL schema is
  needed only if a verb uses GraphQL; none in this table does.
- **The gate** is J1-ci: J1's CI steps redone through `purlis forge ci`, on both forges, against
  the fake forge, on every PR that touches the forge route (B15).

### 10. The CLI transport gets no real-forge check

ADR 0070 §7's "native, then the CLI transport, compared" never ran, and #8825 §5 left phase B to
decide whether `forge/cli.rs` gets a real-forge check. **It does not.** A `purlis forge` verb is
forwarded to the app and sent over the native transport with the brokered sign-in (ADR 0128), so
no chat request travels the CLI transport. Its argv stays tested by ADR 0070 §7's CLI argv run.
This is revisited if a chat's request ever reaches the CLI transport.

## What changes where

Nothing changes in code with this ADR. Phase B's tickets make these changes:

- **`crates/purlis-core/src/forge/backend.rs`**: the `Ci` area trait in `ForgeBackend`, the
  `GithubCi` and `GitlabCi` traits, and the envelope's neutral types (B2 to B9).
- **`crates/purlis-core/src/forge/proxy/`**: `context.via` on the request context and the audit
  rows (B2); the retirement refusals (B13).
- **`crates/purlis-cli`**: `purlis forge ci`, forwarding to the app (B2).
- **The app**: the forwarding endpoint and the `forge_ci` MCP tool (B2).
- **`docs/forges.md`**: the `purlis forge ci` reference and the parity table (B14), and a
  changelog fragment for each verb people would notice.

## What was rejected

- **A new layer or a second client beside the seam:** two lists of what a chat may do, and two
  places for a forge's quirks.
- **A forge CLI run by `purlis forge`** to save building the bodies: the CLI's login would decide
  again, outside the route.
- **An MCP tool per verb:** the measured adoption of one tool was 3 calls; ten would not do
  better, and each costs every chat's context.
- **Run lists, run reads and artifacts as native nouns** (`actions`, `pipelines`): 14% of calls
  behind a noun that errors on the other forge (matrix C.3).
- **Refusing covered `gh` intents from day one**, or holding `gh run view --log`: the person ruled
  steer first, and a read held for a press would cost more than the log is worth.
- **Retiring an intent through Cedar**, or exposing `via` to policies: reads have no action, and a
  policy could make the two paths differ.
- **Emulating an operation with a different outcome** (a GitLab "dispatch" that creates a
  pipeline unheld, a GitHub "play" that dispatches): the answer would be a lie about what ran.

## What this costs

- **Two bodies per verb**, GitLab's mostly unobserved in use (55 `glab` calls on this machine).
  The fake forge and the live nightly are what keep them honest.
- **A surface to keep at parity with `gh`'s fields** until each intent is retired, and a parity
  test that grows with it.
- **The app is on the path of every `purlis forge` call.** A chat whose app is not running gets
  no answer, where `gh` would still have one through the same route.

## Open points

1. **Phase C's MCP surface.** This ADR fixes one tool for phase B. Recommendation: one tool per
   shared noun (`forge_ci`, `forge_pr`, `forge_issue`), each with a verb argument, decided in
   phase C's ADR from B12's adoption numbers.
2. **`via` outside Cedar.** This ADR keeps it out of Cedar's context. Recommendation: keep it out
   for schema v1; a policy that needs it is a new ruling.
3. **`ci rerun` without `--failed` on GitLab.** GitLab cannot re-run a whole pipeline in place;
   a new pipeline is pipeline create, which is held. Recommendation: refuse it as
   `native-elsewhere` naming `ci pipeline create --ref <ref>`, and never create one unheld.
4. **`ci rerun --failed` on GitLab also retries cancelled jobs.** Recommendation: carry it, with
   `took: retry-also-cancelled`; the outcome a chat wants (the failures run again) is reached.
5. **An intent read between 50% and 80%** at B12. Recommendation: keep steering, and read it
   again after two more weeks.
