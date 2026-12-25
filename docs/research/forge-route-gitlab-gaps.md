# The forge route's gap cells: GitLab against GitHub

Research, 2026-12-09, part of #7795 (ticket G9a of the 1.0 feature plan, critique 8's c6). No
code. Repo facts are read from `origin/main` at `904d71ab3b`. This is the count G9b's tickets are
sized from: one ticket per group of cells below.

**Amended 2026-12-10** against `origin/main` at `9ad7e2a133`. No file of the route, the held acts
or the app's lookup has changed since `904d71ab3b`, so rows 1 to 64 stand as written. The
amendment adds what the first pass left out: the lock's own probe, `src/forgelock.rs` (rows 65 to
69, a fifth status), a correction to how wide the quick-action refusal is (row 31), the sized
groups G9b is cut into, and which cells the 1.0 MUST list needs ([Groups for G9b](#groups-for-g9b-sized)).

**Amended 2026-12-10 by G9b-B** (the app's lookup on GitLab). Rows 16, 35, 36 and 64 are carried
now, and row 26's GraphQL half stays refused, for the reason the row gives. The line citations in
those rows, and in the two gaps of the ranking that name them, are read from the G9b-B branch
merged with `origin/main` at `37ceb339d6`. The counts move from 8 refused cells to 4.

**Amended 2026-12-10 by G9b-F and G9b-J.** Rows 19 and 63 move from "differently" to "same":
GitLab's GraphQL adds reviewers on the recorded project's merge requests with GitHub's bound (only
adding), and its table reaches the merge train, the jobs and a diff note's place. Row 35's
mutation half is carried: a merge request's own milestone mutation places its milestone as row
35 does.

**Amended 2026-12-10 by G9b-C** (the person's ruling on #7795). Row 31 stays "differently", but
narrower: a GitLab quick action that only changes the item it is written on (`/label`,
`/unlabel`, `/assign_reviewer` or `/reviewer`, `/estimate`, each with arguments of one strict
shape) is carried. Every line is still read, one in a code block, an HTML block, a `>>>` quote,
a list item or a quote included: GitLab's readers of blocks differ by version. `/milestone` stays
refused: the text cannot say whether a `%name` is the project's milestone or a group's. The
counts do not move. Citations in row 31 are read from the G9b-C branch at `2a8cf5faec`.

**What was read.** The core's route, `crates/purlis-core/src/forge/proxy/` (`rest.rs`,
`graphql.rs`, `policy.rs`, `git.rs`, `schema.rs`), the held acts it hands over
(`crates/purlis-core/src/heldact/`), and the app's half, `app/src-tauri/src/forgeroute/`, where
`objects.rs` answers the core's questions about ids, heads and branch tips. Nothing was run against
a live forge. Where a row says what `glab` sends, it is from memory and marked **[verify]**.

**Scope.** One row per operation the route handles for GitHub: carried, held for the person's
press, or refused on purpose. A refusal that holds on both forges is still a row ("handled the
same"), because a gap cell is about parity, not about what is allowed. Each row cites where the
GitHub side and the GitLab side are decided. The page stays class-level: it names routes and
refusal codes, never a shape a guard lets through.

## The five statuses

- **Same**: GitLab's equivalent is decided as GitHub's is, with the same outcome.
- **Differently**: GitLab's equivalent is decided, but by another route or rule, or with a
  narrower or wider outcome. The cell says how.
- **Refused**: GitLab has an equivalent the route does not carry, where GitHub's is carried. The
  cell gives the refusal's code.
- **Not reached**: the route has no GitLab arm for it, because GitLab has no equivalent the route
  models. A request a chat might send anyway falls to `NotOnList`.
- **Unproven** (the lock's rows only): GitLab's route is closed by the same environment as
  GitHub's, but the probe that proves it runs for GitHub alone, so nothing shows it closed.

## Counts

| Status | Cells |
|---|---|
| Same | 39 |
| Differently | 20 |
| Refused | 3 |
| Not reached | 2 |
| Unproven | 5 |
| **Total** | **69** |

The refused cells (eight before G9b-B, three since G9b-D) are the gaps G9b has to rule on. Five of the twenty "differently" cells
also cost a GitLab chat something on a normal day (rows 3, 21, 31, 39 and 44). The ranking below
counts those too. The five unproven cells are the lock's (rows 65 to 69): no chat meets them in its
work, but they bound what the lock may claim for a GitLab repo.

## Gaps a GitLab chat hits in a normal day, by how often

Ranked by how often a chat working through issue → MR → review → CI → merge would meet each one.
The frequency is judged from the work, not measured: no log of GitLab chats exists yet.

1. **A comment or description with a line that opens like a command is refused** (row 31,
   `QuickAction`). *Narrowed by G9b-C, 2026-12-10:* `/label` and `/unlabel` with labels by name,
   `/assign_reviewer` (or `/reviewer`) with `@username`s and `/estimate` with a duration are
   carried, and every line is still read, in a code block or not; every other action, `/milestone`
   included, still refuses the whole text. What follows is the first pass's reading. Every note, MR description and issue body on GitLab is read for GitLab's quick
   actions, and any one refuses the write, including in a code block and including lines that
   only look like one. GitHub refuses only merge commands. Every comment a chat writes is exposed
   to it. *Corrected 2026-12-10:* the refusal is narrower than "a file path at the start of a
   line". It reads a line as GitLab's own parser does, a `/` and a single word at its start
   (`commands.rs:123`), and refuses the three label actions whatever follows them
   (`commands.rs:113`). So a chat meets it less often than the first pass said, but still on
   ordinary text.
2. **A job can't be retried on its own** (row 40, `NotOnList`). Only a whole pipeline's retry is
   carried (`rest.rs:114`). A flaky job means retrying the pipeline, and `glab ci retry` retries
   a job **[verify]**. GitHub carries rerun of failed jobs. *Since G9b-D (2026-12-10):* a job's
   retry, and a pipeline's, is carried where GitLab says it ran on a branch the chat owns
   (`check_retry`); see row 40.
3. **Opening an MR from a branch the person pushed for the chat is refused** (row 16,
   `UnownedPullHead`). The app reads a branch's tip on GitHub only (`objects.rs:280`, `:586`), so
   the branch-folder hold of #8356 never opens an MR on GitLab. An MR from a branch the chat
   pushed itself is carried as on GitHub. *Carried since G9b-B* (`objects.rs:401`).
4. **A merge's press depends on a setting a Developer may not see** (row 44). The press reads
   `merge_trains_enabled` (`forge/gitlab/mod.rs:886`, `:971`), which gitlab.com Free leaves out of
   a Developer's answer. #9289 is open, and P1 rules the absent field refused, so on GitLab Free a
   Developer's every landing is handed to the person.
5. **An MR's head is brought up to date only by a rebase, and only on the chat's own push** (row
   21). GitLab has no merge form of update-branch, so `HeadWrite::Rebase` (`rest.rs:1694`) applies
   always, and the #8356 hold never applies to a rebase (`policy.rs:1843`). A branch the person
   pushed or allowed can't be updated from the chat at all.
6. **Retrying a pipeline is the only CI write**: no new MR pipeline and no trigger (row 42,
   `WorkflowDispatch(GitLab)`). That is a separate question for the person by design
   (`policy.rs:283`). *Ruled 2026-12-10 (G9b-D):* triggers and a new pipeline stay refused; a
   retry on the chat's own branch is carried (row 40).
7. **Reviewers are set by REST only** (row 19): GitLab's GraphQL reviewer mutation is not on the
   list (`GraphqlUnknownMutation`). `glab` sets them by REST **[verify]**, so this is rare.
   *Since G9b-F (2026-12-10):* `mergeRequestSetReviewers` adds reviewers by username on the
   recorded project's MRs; replacing or removing them stays refused, as on GitHub.
8. **Comments, threads and milestones named by a GraphQL id** (rows 35, 36): the core carries
   them (`graphql.rs:2080`), but the app answers no GitLab id (`objects.rs:481`), so they fail
   closed as `GraphqlOtherRepo` and `MilestoneNotCarried`. A merge request's milestone set by
   its own GraphQL mutation is refused before that, as `GraphqlUnknownMutation`: it is not on
   GitLab's list (`graphql.rs:202`), where GitHub's `updatePullRequest` takes a milestone id.
   *Since G9b-F (2026-12-10):* `mergeRequestSetMilestone` is on the list, its milestone placed
   as row 35's is. `glab` comments by REST
   **[verify]**, so a chat meets this only through hand-written GraphQL. *Carried since G9b-B*,
   but a thread resolved by GraphQL id (row 26) still is not.
9. **Issue links and epics** (row 33): not carried, and a parent or epic key refuses the write as
   `OtherRepo` (`rest.rs:1280`). *Since G9b-G (2026-12-10):* a link between two issues of the
   recorded project is carried; reading or removing one, and epics, stay refused.
10. **Search** (row 12): no project search route on GitLab's read list, and no `search` root in
    its GraphQL. *Since G9b-G (2026-12-10):* the project's REST search of issues, merge requests
    and commits is carried.
11. **Job artifacts on a self-managed instance's object storage** (row 38): only gitlab.com's own
    bucket is followed (`policy.rs:591`). *Since G9b-I (2026-12-10):* the project's committed
    `[gitlab_ci_storage]` names one storage host per instance, and a read's redirect there is
    followed as the bucket's is, once the person accepts it.

## The table

GitHub's side first, then GitLab's. Paths are under `crates/purlis-core/src/` unless they start
with `app/`. `rest.rs`, `graphql.rs`, `policy.rs`, `git.rs` and `schema.rs` are in
`forge/proxy/`. `recognise.rs`, `prepare.rs` and `ci.rs` are in `heldact/`.

### Account and host

| # | Operation (GitHub) | GitHub | GitLab | Status |
|---|---|---|---|---|
| 1 | Who the token is, and the API root `gh` checks | `GET /`, `user`, `meta`, `rate_limit` (`policy.rs:602`) | `api/v4/user`, `api/v4/version` (`policy.rs:609`) | Same |
| 2 | A call that names no host | `github.localhost` read as the one GitHub host (`policy.rs:930`) | No alias: `glab` reaches the host itself through `CONNECT` (`policy.rs:964`) | Differently |
| 3 | Following a download off the forge's host | Tunnelled to GitHub's download hosts, for github.com only (`policy.rs:964`) | gitlab.com's one artifact bucket only (`policy.rs:591`). A self-managed instance's object storage is not followed. *Since G9b-I:* also the one host the project's committed `[gitlab_ci_storage]` names for that instance (host and port), once accepted, for a read's redirect only (`follows_gitlab_ci_storage`); a host it does not name, or names for another instance, is not followed | Differently |

### Repository reads

| # | Operation (GitHub) | GitHub | GitLab | Status |
|---|---|---|---|---|
| 4 | The repo itself | `rest.rs:1128` | `rest.rs:1128` | Same |
| 5 | Branches, files, readme, languages, contributors | `rest.rs:1140` | `repository/{tree,files,blobs,branches,contributors}`, `languages` (`rest.rs:1169`, `:1173`) | Same |
| 6 | Git objects (refs, trees, blobs, commits) | `git/*` (`rest.rs:1143`) | `repository/*` (`rest.rs:1173`, `:939`) | Same |
| 7 | Commits, one commit, its statuses | `rest.rs:903`–`908` | `repository/commits/*`, `statuses`, `diff`, `comments` (`rest.rs:939`–`943`) | Same |
| 8 | Compare two refs | Each side read as the repo's own (`rest.rs:1098`) | A `from_project_id` must be the project's own id (`rest.rs:1098`, `:1171`) | Differently |
| 9 | Labels, milestones, tags, releases | `rest.rs:1140` | `rest.rs:1169`, `:1173` | Same |
| 10 | The rules over the repo, read | Rulesets, rules of a branch (`rest.rs:79`) | Protected branches, approval rules (`rest.rs:87`). Push rules and approval settings stay `Ruleset` | Differently |
| 11 | Dependabot alerts | `rest.rs:1151` | No arm. GitLab's vulnerability routes fall to `NotOnList` | Not reached |
| 12 | Search issues, pull requests, commits | REST `search/issues`, `search/commits` (`policy.rs:1397`), GraphQL `search` (`graphql.rs:837`) | Not on the read list (`rest.rs:1167`): `NotOnList`. Not a GraphQL root (`graphql.rs:851`): `GraphqlFieldNotCarried`. *Since G9b-G:* `projects/:id/search` of `issues`, `merge_requests` or `commits` is carried (`project_search_ok`); a group's or the instance's search, and other scopes, stay refused | Same (REST) |

### Pull requests and merge requests

| # | Operation (GitHub) | GitHub | GitLab | Status |
|---|---|---|---|---|
| 13 | List and view | `rest.rs:884`–`885` | `rest.rs:912`–`913`. `render_html` is taken off, not refused (`rest.rs:1121`) | Same |
| 14 | Files, diff, commits | `rest.rs:886`–`887` | `changes`, `diffs`, `versions`, `commits` (`rest.rs:914`–`923`) | Same |
| 15 | Open one from a branch the chat pushed | `POST pulls`, head the chat's (`rest.rs:809`, `:397`) | `POST merge_requests`, `source_branch` the chat's, `target_project_id` its own (`rest.rs:837`, `:397`, `:1308`) | Same |
| 16 | Open one from a branch the person pushed for the chat (#8356) | The forge's tip is read and matched to the chat's branch folder (`rest.rs:368`; `objects.rs:401`) | Carried by G9b-B: the app reads the branch by REST and takes its commit only where the answer names that very branch (`objects.rs:401`, `:451`). REST's `POST merge_requests` and GraphQL's `mergeRequestCreate` (`graphql.rs:1861`) both take it. A source-branch delete still needs the chat's own push | Same |
| 17 | Edit, close, reopen | `PATCH pulls/{n}` (`rest.rs:810`) | `PUT merge_requests/{iid}` (`rest.rs:838`). An edit that asks the forge to delete the source branch once merged needs the chat's own push (`rest.rs:438`) | Differently |
| 18 | Draft and ready | GraphQL (`graphql.rs:186`) | `mergeRequestSetDraft` by project path (`graphql.rs:205`) | Same |
| 19 | Request reviewers | REST `requested_reviewers` (`rest.rs:818`), adding only. GraphQL `requestReviews` is `GraphqlEditNotCarried`: the route places no user or team id, so no add-only form can be checked | REST, in the MR's `PUT` (`rest.rs:838`). *Since G9b-F:* GraphQL `mergeRequestSetReviewers` on an MR of the recorded project, by username, with `operationMode: APPEND` only, as GitHub's carried REST request only adds (`check_merge_request_set`); `REPLACE` (the default) and `REMOVE` are `GraphqlEditNotCarried`, another project's MR `GraphqlOtherRepo` | Differently (both add only) |
| 20 | Assignees | REST carried. GraphQL assignee mutations `GraphqlEditNotCarried` (`graphql.rs:785`) | REST and `mergeRequestSetAssignees` both carried (`graphql.rs:206`) | Differently |
| 21 | Bring the head up to date | `update-branch` (`rest.rs:813`). The merge form also takes the #8356 hold (`policy.rs:1843`) | `rebase` only (`rest.rs:841`), read as a rewrite always (`rest.rs:1694`): the chat's own push only (`policy.rs:1830`) | Differently |
| 22 | Create and update by GraphQL | `graphql.rs:182`–`185` | `mergeRequestCreate`, `mergeRequestUpdate` (`graphql.rs:203`) | Same |
| 23 | Inline review comments and replies | `rest.rs:821`–`827` | Discussions and their notes (`rest.rs:846`–`866`) | Same |
| 24 | Read reviews | `rest.rs:891`–`893` | `approval_state`, `participants`, `award_emoji` (`rest.rs:922`–`927`). The MR's approval routes stay unread | Differently |
| 25 | Submit a review or an approval | `Approval` (`rest.rs:673`) | `Approval` (`rest.rs:677`–`681`) | Same |
| 26 | Resolve a thread | GraphQL `resolveReviewThread` (`graphql.rs:199`) | REST, a discussion's `PUT` (`rest.rs:867`). `discussionToggleResolve` stays refused (`GraphqlOtherRepo`): GitLab's GraphQL has no root that reads a discussion by its global id, so the app cannot place one (`objects.rs:147`). REST's route names its project, so it needs no lookup | Differently |

### Issues

| # | Operation (GitHub) | GitHub | GitLab | Status |
|---|---|---|---|---|
| 27 | List and view | `rest.rs:897`–`898` | `rest.rs:931`–`932` | Same |
| 28 | Open | `rest.rs:828` | `rest.rs:869`. A parent or epic key is `OtherRepo` (`rest.rs:1280`) | Same |
| 29 | Edit, close, reopen | `rest.rs:829` | `rest.rs:870` | Same |
| 30 | Comment, edit a comment, read comments | `rest.rs:830`–`831`, `:899` | Notes (`rest.rs:871`–`872`, `:933`) | Same |
| 31 | What a comment's or a body's text may say | Merge commands refused: `MergeCommand` (`rest.rs:1312`) | The same, and any quick action but `/label`, `/unlabel`, `/assign_reviewer` (`/reviewer`) and `/estimate` with arguments of their strict shape, on any line, a code block's included: `QuickAction` (`rest.rs:1320`, `graphql.rs:1834`; `commands.rs:133`, `:178`) | Differently |
| 32 | Add and remove labels | Their own routes (`rest.rs:832`–`833`) | Inside the issue's or MR's `PUT` (`rest.rs:870`). Labels by id are `LabelById` on both | Differently |
| 33 | Sub-issues, blocked-by | `rest.rs:1352`, `:1387` | Issue links not on the write list: `NotOnList`. Epic or parent keys: `OtherRepo` (`rest.rs:1280`). *Since G9b-G:* a link to an issue of the recorded project is carried (`check_issue_link`); one to another project is `OtherRepo`; reading and removing links stay `NotOnList` (the link id can't be placed) | Same (adding) |
| 34 | Create and update by GraphQL | `graphql.rs:181` | `createIssue`, `updateIssue` by project path (`graphql.rs:202`) | Same |
| 35 | A milestone named by GraphQL id | Placed by the app's lookup (`objects.rs:342`) | Carried by G9b-B: each recorded project on the forge's host and port is asked by REST in turn, and the milestone is placed where its `project_id` is that project's recorded id (`objects.rs:751`, `:467`). One of another project, or a group's, is `MilestoneNotCarried` (`graphql.rs:1949`). *Since G9b-F:* `mergeRequestSetMilestone` sets or clears (`null`) an MR's milestone the same way (`check_merge_request_set`) | Same |
| 36 | A comment or thread named by GraphQL id | `addComment` and the rest, placed by the app (`objects.rs:342`) | Carried by G9b-B: a merge request, an issue and a note are placed by GitLab's read of their global id (`objects.rs:307`), as the type their key takes (`graphql.rs:2117`). A discussion id is not placed (row 26) | Same |

### CI

| # | Operation (GitHub) | GitHub | GitLab | Status |
|---|---|---|---|---|
| 37 | Read runs, jobs, checks | `actions/{runs,jobs,artifacts,workflows}`, check runs and suites (`rest.rs:1160`, `:1140`) | Pipelines, their jobs and test reports, `jobs` (`rest.rs:946`–`951`, `:1169`). No `bridges` or `variables` | Differently |
| 38 | A job's log and artifacts | Redirected to GitHub's hosts, tunnelled (row 3) | Served by the instance. gitlab.com's bucket only (`policy.rs:591`). *Since G9b-I:* and the instance's storage host the project names (row 3) | Differently |
| 39 | Rerun a run | `rerun` (`rest.rs:105`) | A pipeline's `retry` (`rest.rs:118`). *Since G9b-D:* only where GitLab says it ran on a branch the chat owns, at the commit the chat owns (row 40) | Differently |
| 40 | Rerun failed jobs, or one job | `rerun-failed-jobs` (`rest.rs:106`) | A job's retry: `NotOnList`, on purpose, before G9b-D. *Since G9b-D:* a job's or a pipeline's retry (`rest.rs:118`) is carried where GitLab says (read by the app's lookup, `ObjectRepo::ci_ref`) it ran on a branch the chat owns, as a workflow dispatch's branch is decided, and at the commit the chat owns there now (`check_retry`, `rest.rs:1758`). The default or a protected branch, another chat's, an earlier commit of the chat's own branch or one GitLab does not name, a tag, a merge request's ref, and a job GitLab does not place in the project are `CiRetry(…)`. Narrower than GitHub, which reruns any run of the repo | Differently |
| 41 | Approve a fork's run, start a manual job | `Approval` (`rest.rs:674`) | `play`: `Approval` (`rest.rs:683`–`684`) | Same |
| 42 | Run a workflow on a branch | `workflow_dispatch` on a branch the chat owns (`rest.rs:127`, `:1537`) | Pipeline triggers: `WorkflowDispatch(GitLab)` (`rest.rs:135`, `:1666`; `policy.rs:283`). *Ruled 2026-12-10 (G9b-D):* triggers and a new pipeline (`POST pipeline`, `POST pipelines`) stay refused; a retry on the chat's own branch is row 40's | Refused |
| 43 | A push that changes a CI file | Held. Workflow files, pushed with the second credential (`prepare.rs:424`) | Held. Any YAML file and the configured path (`ci.rs:591`), pushed with the everyday sign-in | Differently |

### Merging

| # | Operation (GitHub) | GitHub | GitLab | Status |
|---|---|---|---|---|
| 44 | Merge by REST | Held (`recognise.rs:308`). With `guards.merge` open, carried if it pins its head (`rest.rs:1675`) | The same (`recognise.rs:308`), plus the merge flag in a query (`rest.rs:1217`). The press reads `merge_trains_enabled` (`forge/gitlab/mod.rs:886`), absent for a Free Developer (#9289) | Differently |
| 45 | Merge by GraphQL | `mergePullRequest` (`graphql.rs:224`, `:243`) | `mergeRequestAccept`. A strategy key is refused (`graphql.rs:418`) | Same |
| 46 | Join the merge queue | `enqueuePullRequest`, held as an enqueue (`graphql.rs:243`) | Joining a merge train is held as a merge (`recognise.rs:332`; `rest.rs:575`). The train read is carried (`rest.rs:929`) | Differently |
| 47 | Auto-merge | `Merge` (`rest.rs:173`; `graphql.rs:277`) | Merge when the pipeline succeeds: `Merge` (`rest.rs:1680`) | Same |
| 48 | Undo auto-merge, leave the queue | `graphql.rs:224` | Cancel merge-when-pipeline-succeeds (`rest.rs:287`) | Same |
| 49 | Merge two branches with no request | `MergesWithoutRequest` (`recognise.rs:324`) | GitLab has no such route | Not reached |

### Refs, tags, releases, forks

| # | Operation (GitHub) | GitHub | GitLab | Status |
|---|---|---|---|---|
| 50 | Make a branch through the API | `RefWrite` (`rest.rs:754`) | `RefWrite` (`rest.rs:754`) | Same |
| 51 | Delete a branch through the API | `RefDelete` (`rest.rs:754`) | `RefDelete`, merged branches too (`rest.rs:754`) | Same |
| 52 | Write a commit through the API | `CommitWrite` (`rest.rs:754`) | `CommitWrite`, `repository/files` and `commits` (`rest.rs:754`) | Same |
| 53 | Make a tag | Held (`recognise.rs:315`) | Held (`recognise.rs:339`) | Same |
| 54 | Make a release | Held (`recognise.rs:321`) | Held (`recognise.rs:341`). Draft and pre-release refused at the ask (`prepare.rs:327`) | Differently |
| 55 | Edit or delete a release, add an asset | `ReleaseEdit` (`recognise.rs:326`) | `ReleaseEdit` (`recognise.rs:329`) | Same |
| 56 | Move or delete a tag | `TagMoved`, `TagDeleted` (`recognise.rs:319`–`320`) | `TagDeleted`. GitLab has no move route (`recognise.rs:340`) | Same |
| 57 | Fork | Held (`recognise.rs:322`) | Held (`recognise.rs:342`) | Same |

### Git over HTTPS

| # | Operation (GitHub) | GitHub | GitLab | Status |
|---|---|---|---|---|
| 58 | Clone and fetch | `git.rs` | `git.rs` | Same |
| 59 | Push under the push rule. Push options refused | `policy.rs:1652` | `policy.rs:1652` | Same |
| 60 | A public archive or release download | `git.rs:65` | `-/archive`, `-/releases/*/downloads` (`git.rs:84`) | Same |

### The floor: administration and rules

| # | Operation (GitHub) | GitHub | GitLab | Status |
|---|---|---|---|---|
| 61 | Hooks, keys, secrets, variables, members, settings | `Admin` (`rest.rs:143`, `:611`) | `Admin` (`rest.rs:633`–`651`) | Same |
| 62 | Write a rule | `Ruleset` (`rest.rs:62`, `:652`) | `Ruleset` (`rest.rs:660`–`671`) | Same |

### GraphQL reads

| # | Operation (GitHub) | GitHub | GitLab | Status |
|---|---|---|---|---|
| 63 | Read the repo's objects through the field tables | `repository(owner:, name:)`, the GitHub table (`schema.rs:265`) | `project(fullPath:)`, a smaller table (`schema.rs:607`). *Since G9b-J:* the merge queue as `mergeTrains` and their cars, check runs as `jobs` (and a job's `detailedStatus` and `stage`), and a review thread's place as a note's `position` and the MR's `diffRefs`. A car's `targetProject` and a bridge job's `downstreamPipeline` stay off: no field of the table leads to another project, a group or a namespace (`schema/gitlab_tests.rs`) | Same |
| 64 | Read by node id | `node`, `nodes` (`graphql.rs:1481`) | Carried by G9b-B as GitLab's own roots: `issue(id:)`, `mergeRequest(id:)`, `note(id:)` and `milestone(id:)` (`graphql.rs:867`), each with its one `id` placed in a project of the chat's as the type the root returns (`graphql.rs:1596`), and read through the field tables. GitLab has no `node(id:)` | Differently |

### The lock: no path from a chat to the person's forge login

Added 2026-12-10. `src/forgelock.rs` closes the routes to the person's own login by the chat's
environment and proves it with a probe per harness (`forgelock.rs:730`), recorded in `PROBED`
(`:633`). The environment sets GitLab's half too (`GLAB_CONFIG_DIR`, `:423`), and the browser and
connector refusals name both forges (`:477`, `:512`). The probe tries only GitHub's routes.

| # | Route (GitHub) | GitHub | GitLab | Status |
|---|---|---|---|---|
| 65 | The forge's CLI with no minted token | `gh api user` in the chat's environment (`forgelock.rs:731`) | `GLAB_CONFIG_DIR` is an empty folder (`:423`), but no `glab` try | Unproven |
| 66 | The real CLI by its absolute path | The real `gh` by path (`:733`) | No `glab` try | Unproven |
| 67 | git over https | `git credential fill` for `github.com` (`:738`) | No try for a GitLab host | Unproven |
| 68 | ssh's own configuration for the host | `ssh -G github.com` (`:746`) | No try for a GitLab host | Unproven |
| 69 | The CLI's own keyring login | `GhKeychain`, recorded open (`:135`) | `glab`'s keyring storage of its token **[verify]** has no `Route`, so it is neither closed nor recorded open | Unproven |

No harness version is `Locked` today (`PROBED`), so none of these makes the window say something
false now. Each becomes a false "locked" the day a version is recorded with no route open while
the probe has tried only github.com.

**Carried on GitLab only**, not counted: a file uploaded for a comment (`POST uploads`,
`rest.rs:873`; `policy.rs:1499`). GitHub has no API route for it.

## Which cells the 1.0 MUST list needs

The 1.0 MUSTs (feature plan v2, section 1) are #8842, #7214, #4362, #568 with #735 to #741, and
the lock's #7207 and #7208. #7795 is not one of them. A cell is **MUST** only where one of those
issues meets it. The test is what a chat started from the Work view on a GitLab item does (#739,
#740): read the issue, push its own branch, open an MR from it, comment, read and retry CI, and
ask for the merge. The rest of #738 to #741 is the app's own acts with the person's sign-in, which
the route does not decide.

- **MUST: row 44 only**, the merge press on gitlab.com Free (#9289). It is already ticketed as
  G0 and is not a G9b ticket.
- **Every other cell can wait.** The cells that would cost the #739 and #740 flow something are
  the quick-action refusal (row 31) and the CI retry granularity (rows 40, 42). Neither stops that
  flow: an MR body with "Closes #n" holds no quick action, and a pipeline's retry is carried. Each
  needs the person's ruling before code. Row 16 (an MR from a branch the person pushed for the
  chat) is not the Work view's path: there the chat pushes its own branch, and the record makes it
  the owner (`policy.rs:1827`).
- **Waits with a trigger: rows 65 to 69.** They become MUST for #7208 the day any harness version
  is recorded `Locked` while a chat on a GitLab repo would show it. Until then the lock says "not
  locked" everywhere, which is true.

## Groups for G9b, sized

One ticket per group. Sizes are task-days of build, before fix rounds. "Ruling" means the
person decides first, and the size is for the build once the ruling allows it. Under a "stay
refused" ruling the ticket is a gap cell named in #7795, and nothing is built. Paths are under
`crates/purlis-core/` unless they start with `app/` or `tools/`.

| Group | Cells | Needs | Size | Files | 1.0 |
|---|---|---|---|---|---|
| **A. GitLab verdict census** | none closed; it makes every REST and GraphQL row a diff someone reads | GitLab's published REST description for project routes **[verify: it covers only part of v4]**, and a `Project` field list | 1.5 to 2 | new `tests/it/the_forge_census_holds_the_proxys_verdict_on_every_gitlab_project_route_and_field.rs`, `tests/fixtures/forge-census/{gitlab.tsv,gitlab-rest-operations.tsv,README.md}`, `tools/forge-census-rest-operations.mjs` and its test, `tests/it/main.rs` | Wait |
| **B. The app's lookup on GitLab** | 16, 26 (its GraphQL half), 35, 36, 64 | none | 1.5 | `crates/purlis-core/src/forge/runobjects.rs`, `objects/tests.rs`; `forge/proxy/graphql.rs` and `schema.rs` for GitLab's object roots (row 64; GitLab's roots by global id **[verify]**) | Wait |
| **C. Quick actions read by what they do** | 31 | Ruled 2026-12-10: `/label`, `/unlabel`, `/assign_reviewer`, `/milestone`, `/estimate`; built without `/milestone`, whose `%name` the text cannot place | 0.5 to 1 | `forge/proxy/commands.rs` and its tests, `forge/proxy/rest.rs` (`check_body`) | Wait |
| **D. GitLab CI writes** | 40, 42 | Ruled 2026-12-10: a retry on the chat's own branch; triggers and new pipelines stay refused | 0.5 per write allowed | `forge/proxy/rest.rs` (`GITLAB_CI_WRITES`, `check_retry`), `forge/proxy/policy.rs` (`RetryRef`), `crates/purlis-core/src/forge/runobjects.rs` (`ci_ref`) | Wait |
| **E. A head update that keeps history** | 21 | Ruling: may the #8356 hold ever take a rebase | 0.5 | `forge/proxy/policy.rs` (`owns_head`), `forge/proxy/rest.rs` (`HeadWrite::Rebase`) | Wait |
| **F. Reviewers and milestone by GraphQL** | 19, 35 (its mutation half) | none | 0.5 | `forge/proxy/graphql.rs` (`mutation_allowed`, `takes`) and its tests | Wait |
| **G. Issue links and project search** | 12, 33 | none; each row with its other-project check | 1 | `forge/proxy/rest.rs` (`GITLAB_READS`, `write_class`), `forge/proxy/graphql.rs` (`root_allowed`), `forge/proxy/policy.rs` | Wait |
| **H. The lock's GitLab probe** | 65 to 69 | A fixture person for `glab`; whether `glab` keeps a token in the keyring **[verify]** | 1 | `src/forgelock.rs`, `src/forgelock/tests.rs`, `tests/it/a_chat_with_no_mint_has_no_forge_credential.rs` | Wait, MUST on the trigger above |
| **I. Self-managed CI storage** | 3, 38 | Ruled 2026-12-10: one storage host per instance, named in the committed settings | 0.5 to 1 | `forge/proxy/policy.rs` (`follows_gitlab_ci_storage`), `enforcement.rs` (`[gitlab_ci_storage]`), `listener/serve.rs` | Wait |
| **J. GraphQL table depth** | 63 | `glab`'s own queries, read for the fields it selects **[verify]** | 0.5 | `forge/proxy/schema.rs` and `schema/tests.rs` | Wait |

**Not ticketed:** row 44 (G0), and rows 11 and 49, where GitLab has nothing the route models.

**Total:** 7.5 to 10 task-days of build across ten tickets, of which 2.5 to 4.5 wait on four
rulings (C, D, E, I). None is on the 1.0 path, so the plan's estimate does not move. H joins it on
its trigger, for one day.

**Order.** A first if G9b is built as the plan's seam says ("a census row per missing verb"). The
census decides with no object lookup (`NoObjects`), so it cannot show B's cells: B's red test is an
app lib test in `forgeroute/objects/tests.rs`, and H's is the probe's own `it` test. C, D, E and I
wait for their rulings, and F, G and J follow A in any order. All but A and H are in
`forge/proxy/` or the app's half of the route, where the plan's section 5 already has G9b meet
W9: land W9's `forge/proxy/audit.rs` change first.
