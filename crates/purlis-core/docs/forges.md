# Forges: GitLab and GitHub

A **forge** is a code-hosting platform `purlis` talks to — GitLab or GitHub today. Every
forge operation `purlis` performs goes through **one seam**: a small set of traits, one per
area, that each forge implements once ([ADR 0070](../../../docs/adr/0070-a-forge-is-one-seam-with-a-native-client-per-forge-and-gh-and-glab-are-its-fallback.md)).
A backend builds each request once, and a **transport** sends it. There are two. The **CLI
transport** is that forge's own official CLI (`gh api`, `glab api`), authenticated once, over
HTTPS, so the token stays in the CLI. The **native transport** (GitHub's, FW-2a; GitLab's,
FW-2b) sends the same request over HTTPS with a token purlis holds, and makes repeated reads
conditional against a per-account ETag store. `forge::route` decides which a call takes, from
its account and its `Caller`: **only a human in the window, on an account purlis holds a
sign-in for, takes the native transport**; a chat, an MCP call, a trigger and every `purlis`
command take the CLI, and no failure is retried on the other.

**Where a sign-in comes from** (#1816). A person signs in under Settings › You › Accounts
(`forge::accounts`, ADR 0077). As the app starts, it hands this machine's sign-ins to its own
forge calls (`forge::signin`), claiming the host's scope first, which a process a chat started
is refused; the `purlis` binary never hands any over. From then on, in the app alone, a call
the person makes in the window on a host they signed in to goes native, its token read from the
account's keyring item for each request: the workspace repo picker, the Doctor's discover, the
save button and the LIVE switch (and the request they open), and the workspace panel's request
and CI column, which then refreshes in the app rather than in a `purlis gl-refresh` child. A
host with no purlis account takes the CLI, and where its login check fails, the window's
message names the purlis sign-in as the fix. Clones and pushes keep the CLI's git credential
helper until #752. [git-policy.md](git-policy.md) says why the CLI's own login
matters to an autonomous agent specifically.

**The repo list on Get a project** (#1818, `repolist`). The welcome's Get a project page lists
what every signed-in account reaches, asking as each account in turn (`Repos::reachable` with
`Owner::every`), so it takes the native transport and never the CLI; a host with no account is
not asked, and says to sign in or paste a URL. Where one host has several accounts, each is
handed over, and a call that names none is asked as the first. A purlis project is found by its
manifest at the repo's top level (`Repos::top_level`, one request per repo): at most
`PROBES_PER_ACCOUNT` repos a listing, sent as the account's background work, so the probes stop
once the account's hour is spent (`budget.rs`) and the list itself, which the person waits on,
still comes. A repo not probed is listed unmarked. Nothing is cloned until the person picks one.

## GitLab

- **What it needs:** in the window, a purlis sign-in to the host (Settings › You ›
  Accounts), or else [`glab`](https://gitlab.com/gitlab-org/cli) installed and
  authenticated (`glab auth login`, then `glab auth status` should say "Logged in"). A
  `purlis` command and a chat always use `glab`.
  `purlis doctor` lists a row for the CLI and one for its auth, and in this version says
  of both that they are not checked yet (#802); `purlis discover` asks `auth status` itself
  before it lists anything.
- **What "group" means:** the GitLab group (or subgroup) whose repos this forge block
  tracks. `include_subgroups` is always on, so a group tracks everything beneath it too.
- **Default host:** `gitlab.com`. Declare `host = "gitlab.example.com"` in the
  `[[forge]]` block for a self-hosted instance (GitLab Enterprise/CE) — every `glab`
  call is then made with `--hostname` set to that host explicitly, so it never silently
  falls back to whatever `glab`'s own ambient default happens to be.

## GitHub

- **What it needs:** in the window, a purlis sign-in to the host (Settings › You ›
  Accounts), or else [`gh`](https://cli.github.com/) installed and authenticated (`gh
  auth login`, then `gh auth status`). A `purlis` command always uses `gh`. With the one-login
  train (ADR 0128, not in a build yet), a chat holds **no forge token**: it reaches GitHub (and GitLab) through purlis's own proxy as you, with
  your sign-in, inside the repos recorded for that chat and no further (ADR 0128). Every chat
  is on this one route. There is no agent identity, no GitHub App the organisation registers
  for a chat, and no token a vault hands a chat: a project's `mint = "github-app"` line and a
  tool that hands a vault value in `GH_TOKEN` or `GITLAB_TOKEN` still load, run nothing, and
  raise a Notice and a `purlis doctor` row that say to sign in under Settings › Accounts and
  delete the line. purlis never deletes a vault item or a keyring entry for you: it offers, and
  waits for your press. A runner holds no sign-in either: with the desktop present its forge
  calls go to the desktop's proxy, and a headless runner uses a token connection the operator
  provisions. Every chat is also on the lock's baseline: `gh`'s config folder emptied, git's
  credential helpers emptied (yours, the system's, a repository's own) with no prompt, its ssh
  agent socket emptied and git's ssh told no agent (not in Claude Code, whose sandbox sets git's
  ssh itself), `browser_login` to a forge host refused, and its tool calls to a forge connector
  (`github`, `gitlab`, the claude.ai and plugin forms of each, `gh`, `glab`) refused (#7205).
  A chat whose sandbox does not hold your credentials class has these routes only: they deny no
  file, so your `gh` config and `~/.ssh` stay readable there, and with the baseline on every chat,
  that is more chats than a mint alone ever claimed. Open: on macOS `gh`'s keychain token; a helper the chat names itself (`git -c
  credential.helper=…`, `GIT_CONFIG_COUNT=0 git …`, `env -u GIT_CONFIG_COUNT …`); a socket you
  granted; a bare `ssh` reading `~/.ssh/config` (Codex, opencode); Claude Code's own ssh and its
  ssh agent; and a forge server under a name purlis does not list, since connector servers still
  start and only calls to the listed names are refused; a token an MCP server reads from its own
  variable (such as `GITHUB_PERSONAL_ACCESS_TOKEN`, which purlis does not list) is not refused; and
  a program that is not a forge's, under your Allow, is handed what the Allow names. Until that train lands, a build still mints a token for a chat and a chat is on the baseline
  only where its sandbox holds your credentials back.
- **What "owner" means:** a GitHub **org** or a personal **user** account. `purlis`
  tries the org endpoint first and falls back to the user endpoint on a genuine 404 —
  you don't have to say which one it is.
- **Default host:** `github.com`. Declare `host = "github.example.com"` for a GitHub
  Enterprise Server instance, the same way as GitLab above.

## Which forge governs a given repo

Every repo record in `inventory/repos.json` carries a `forge` stamp (which backend
produced it) so a mixed inventory stays unambiguous, and every clone's *own* git policy
(`purlis git-policy`) is resolved from **its own `origin` remote**, not from whichever
forge happens to be first in `charter.toml`. A self-hosted GitLab clone gets `glab`'s
credential helper and *its own host's* SSH→HTTPS rewrite; a `github.com` clone gets
`gh`'s. This is what lets a mixed-forge control plane's clones each authenticate
correctly without you telling `purlis` which is which per repo.

## What purlis asks a forge

Every operation is a method of an area trait in `src/forge/backend.rs`, with a GitHub body in
`src/forge/github/` and a GitLab body in `src/forge/gitlab/`. Nothing else in the core
builds a forge request or matches on the forge to do so. Every call carries a `Caller` (which
surface asked, and whether a person is waiting); the account and principal join it with FW-1.

There are two disciplines, and they stay with the caller: the trait returns what happened.

**Strict:** a failure is an error, because collapsing "the call failed" into "the result was
empty" is how a rate-limited lookup wipes an inventory, or a save opens a second request.

**Permissive:** the status line's open request and CI word (`purlis gl-refresh`). Any failure
answers nothing. Being wrong costs a blank column, retried at the next refresh, and this path
must never break a surface that draws all the time.

The seam speaks neutral types. A listing of repos answers `RepoRecord`s, one per repo, whose
fields are the keys the inventory writes (`name`, `path_with_namespace`, `default_branch`,
`description`, `web_url`, `ssh_url`, `topics`, `forge`) plus the forge's own `id`, and it is
asked for an `Owner`: a GitHub organisation or user, or a GitLab group by its full path.

### The parity table

Measured against GitHub's REST API (version `2022-11-28`) and GraphQL schema, and against the
GitLab 19.4 REST documentation (`gitlab-org/gitlab`, branch `19-4-stable-ee`, `doc/api/`).
Each row has a contract case on both forges in `tests/it/forge_contract.rs`, run against the
recordings in `tests/forge_contract/<forge>/` six times: through the CLI transport on each
forge, and through the native transport on github.com, gitlab.com, a GitHub Enterprise Server
and a self-managed GitLab, the native runs with no `gh` or `glab` on `PATH`. The same suite
checks that the network log lists every REST call in the recordings by a template that keeps no
owner, repo, branch, number or commit. The CLI transport's argv for each is pinned by
`tests/it/a_forge_cli_is_asked_exactly_what_python_asked.rs` and
`tests/it/a_pr_is_opened_or_updated_and_set_to_auto_merge.rs`.

| Area · method | Who calls it | GitHub | GitLab | Discipline | Parity |
|---|---|---|---|---|---|
| `Repos::owned` | `purlis discover` | `GET orgs/{owner}/repos`, then `users/{owner}/repos` on a 404 | `GET groups/{owner}/projects?include_subgroups=true&archived=false&with_shared=false`, then `users/{owner}/projects?archived=false` on a 404 | strict | same |
| `Repos::reachable` | the repo picker (ADR 0055) | `GET user/repos?affiliation=owner,collaborator,organization_member` | `GET projects?membership=true&archived=false` | strict | same |
| `Repos::top_level` | `discover`'s stack probe | `GET repos/{o}/{r}/git/trees/{ref}` (ref, else default branch, else `HEAD`) | `GET projects/{id}/repository/tree` (ref, else the default branch), which lists folders first; both answered as names in byte order | strict | same |
| `Repos::about` | `purlis ws todo promote` (ADR 0088 §5), before it sends; `purlis doctor`'s `project remote` row (SQ-8); the app's going-LIVE confirmation, which says whether the remote is public (ADR 0051, #1369) | `GET repos/{o}/{r}`: `visibility` (else `private`), `archived`, `has_issues`, `permissions.pull`, `security_and_analysis.secret_scanning_push_protection.status` (admins only, else unknown), `permissions.push` (browser proof, #2026) | `GET projects/{path}`: `visibility`, `archived`, `issues_access_level` (else `issues_enabled`), membership from `permissions`, `secret_push_protection_enabled` (else `pre_receive_secret_detection_enabled`; else unknown), Developer access or above as may push, `enforce_auth_checks_on_uploads` (browser proof, #2026) | strict | same |
| `Making::owners_to_create_under` | Create a project on a forge (#1819), its owner picker | `GET user`, then `GET user/orgs` (needs `read:org`) | `GET user`, then `GET groups?min_access_level=30` (Developer and up) | strict | same |
| `Making::create_repo` | Create a project on a forge | `POST user/repos` or `POST orgs/{org}/repos` with `name`, `private` and `auto_init: false` | `POST projects` with `name`, `path`, `visibility`, `initialize_with_readme: false` and, in a group, its `namespace_id`; a name in use (`400`, "has already been taken") is a conflict | strict | same |
| `Making::delete_created_repo` | Create a project, when it is called off or fails after the repo was made | `GET repos/{o}/{r}`, and `DELETE` it only while its `id` is the one the create answered; a `404` is already gone | `DELETE projects/{id}`, by the id the create answered; a `404` is already gone | strict | same, except GitHub reads first: its delete names a path, GitLab's an id |
| `Making::fork_for` | `purlis skill publish` through a fork (#4342): where the account's fork of the source is, or would be | `GET user`, `GET repos/{o}/{r}`, then GraphQL `forks(affiliations: [OWNER], ownerAffiliations: [OWNER])` of the source, so a renamed fork is found; with none, `GET repos/{login}/{r}`: a `404` is none, a `fork` whose `parent.full_name` is the source is the account's, anything else is taken | `GET user`, `GET projects/{source}`, `GET projects/{username}%2F{path}`: one whose `forked_from_project.id` is the source's is the account's, a `404` is none, anything else is taken | strict | same |
| `Making::make_fork` | `purlis skill publish` through a fork, after the person's yes | `POST repos/{o}/{r}/forks`, its answer held to a fork whose `parent` is the source | `POST projects/{source}/fork`, then `GET projects/{id}` until `import_status` is `finished` | strict | same, except GitLab is waited for here: it copies a fork in the background (a publish then waits until git answers on either forge) |
| `WorkItems::create` | `purlis ws todo promote` | `POST repos/{o}/{r}/issues` with `title`, `body` and `labels[]` (`ws:<name>`, private repos only); keyed by `html_url` and `number`, `node_id` beside, the answer's `title`, `state`, `labels` and `milestone` mapped to the work model; every todo value a literal `-f` | `POST projects/{path}/issues` with `title`, `description` and `labels` (`charter::ws::<name>`, private repos only); keyed by `web_url`'s host, `references.full` and `iid`, `web_url` kept as GitLab gives it (gitlab.com's `/-/work_items/N`; `/-/issues/N` read as the same issue), `id` beside, the answer's `title`, `state`, `labels` and `milestone` mapped to the work model; every todo value a literal `-f` | strict | same |
| `WorkItems::read` | the item cache (FW-7) | `GET repos/{o}/{r}/issues/{n}`: `title`, `body`, `state` and `state_reason` (closed only), `type.name`, `labels`, `milestone`, `assignees`; one GraphQL `WorkItem` query for `parent`, `subIssues`, `closedByPullRequestsReferences` (open and merged ones) and `projectItems` (each board's `Status` and the first iteration value; the item's `status` is the first board's that has one, as GitHub keeps no status of an issue's own); `GET …/dependencies/blocked_by` and `…/blocking` only when `issue_dependencies_summary` counts any. More than one answer holds is an error, never a shorter list | `GET projects/{path}/issues/{iid}`: what `create` maps, and `assignees`; one GraphQL `project.workItems(iid:)` query for `workItemType.name`, `duplicatedToWorkItemUrl` and the widgets: hierarchy (`parent`, `children`, an epic keyed `&iid` at its group), linked items (`blocks`, `is_blocked_by`; `relates_to` is no relation the model has), `iteration`, `status` (Premium, GitLab 18.1, asked only where `ItemStatus` is there) and development's `closingMergeRequests` (open and merged ones); the item is `closed_as` a duplicate when it names one, else by its status's category, where asked (`DONE` completed, `CANCELED` not planned); `GET projects/{path}/boards`: each board whose scope (milestone, `No milestone`, labels, assignee) holds the item, its status there the first label list it carries while open; the item's `status` is its own, else the first board's. More than one answer holds is an error, never a shorter list | strict | same |
| `WorkItems::update` | an item's detail pane, when it edits one (W11, W12, #738) | `PATCH repos/{o}/{r}/issues/{n}` with the fields the change names: `title`, `body`, `state` (`open` or `closed`), `labels[]`, `milestone` (its number, or `null` for none); a change that takes every label off then sends `DELETE …/issues/{n}/labels`, once the `PATCH` is made, so it is two calls and the label clear can fail alone after the rest applied. The answer is mapped as `create` maps its, with `body` and `assignees`, and no labels after such a clear | `PUT projects/{path}/issues/{iid}` with `title`, `description`, `state_event` (`close` or `reopen`), `labels` (comma-joined, empty for none), `milestone_id` (`0` for none), and a change that names nothing sends no `PUT` but reads `GET projects/{path}/issues/{iid}`; a milestone is named by its `iid`, as `milestone_progress` lists it, so naming one first asks `GET projects/{path}/milestones?iids[]=<iid>` for its `id`. The answer is mapped as `create` maps its, with `description` and `assignees` | strict | same |
| `WorkItems::search` | `purlis report`'s duplicate check, before a report is filed (#806) | `GET search/issues?q=repo:{o}/{r} is:issue <words>&per_page={n}`, the query one percent-encoded value; a pull request in the answer is left out; each issue mapped as `create` maps its answer | `GET projects/{path}/issues?search=<words>&per_page={n}`, which matches title and description; each issue mapped as `create` maps its answer | strict | same |
| `WorkItems::milestone_progress` | a page's `purlis.forge_milestones` (#6233) and a chat's `forge_milestones` tool, for a clone on either forge (#6476); a subscribed page asks again at most once a minute (`FRESH_SECONDS`), so on GitLab a read costs a call per page and one per milestone each minute | `GET repos/{o}/{r}/milestones?state=open` (or `state=all`), at most three pages of a hundred; each milestone's own `open_issues` and `closed_issues`; `cut` when the third page is full | `GET projects/{path}/milestones?state=active` (or no `state`), at most three pages of a hundred, `active` read as open; a milestone has no issue counts, so one `GET projects/{path}/issues_statistics?milestone=<title>` per milestone listed, the title one percent-encoded value, its `opened` and `closed` counts; `due_date` is a day, `web_url` GitLab's `/-/milestones/N` (#6476) | strict | same |
| `Requests::open_or_update` | a request-mode save (ADR 0051), `purlis change push` | `GET pulls?state=open&head={o}:{b}&base=…`, then `PATCH` or `POST pulls` | `GET merge_requests?state=opened&source_branch=…&target_branch=…`, the repo's own only (never a fork's), then `PUT` or `POST` | strict | same |
| `Requests::open_draft` | `purlis skill publish` (#2781): a new draft request, never adopting one | `POST pulls` with `draft: true` | `POST merge_requests` with a title that starts `Draft:` | strict | same |
| `Requests::state` | a request-mode save | `GET pulls/{n}`: `closed` + `merged` is merged, at `merge_commit_sha` | `GET merge_requests/{iid}`: `merged`, at `squash_commit_sha` else `merge_commit_sha` | strict | same |
| `Requests::by_head` | `purlis change show` and `push` (ADR 0060) | `GET pulls?state=all&head={o}:{b}`, checked against `head.repo.full_name` | `GET merge_requests?source_branch=…&state=all`, the repo's own only | strict | same |
| `Requests::open_draft_from_fork` | `purlis skill publish` through a fork | `POST repos/{source}/pulls` with `head: {login}:{branch}` and `draft: true` | `POST projects/{fork}/merge_requests` with `target_project_id` the source's and a title that starts `Draft:` | strict | same |
| `Requests::by_head_from_fork` | `purlis skill publish` through a fork: a request already open from the same files | `GET pulls?state=all&head={login}:{b}`, checked against `head.repo.full_name` being the fork | `GET merge_requests?source_branch=…&state=all`, only one whose `source_project_id` is the fork's | strict | same |
| `Requests::body` | `purlis change push` (ADR 0060) | `GET pulls/{n}`, its `body` (`null` is empty) | `GET merge_requests/{iid}`, its `description` (`null` is empty) | strict | same |
| `Requests::set_body` | `purlis change push` | `PATCH pulls/{n}` with `body` alone | `PUT merge_requests/{iid}` with `description` alone | strict | same |
| `Requests::merge_when_ready` | a `pr-merge` save's request, on every look (ADR 0051, amended 2026-10-13) | GraphQL `MergeReady` (state, head, `mergeStateStatus`, `reviewDecision`, `isMergeQueueEnabled`, base, whose it is, held to the save's own branch and target: `headRefName`, `baseRefName`, `body`, `isCrossRepository`; `updatedAt`; and the roll-up of its last twenty commits), then the check runs and statuses at the head as `checks_at` reads them (every page, up to a thousand of each); with none at a settled head, GraphQL `ChecksExpected` (the ten most recently updated pull requests into the base, each with its head's roll-up); then `PUT pulls/{n}/merge` with `merge_method` and `sha`, or `enqueuePullRequest` where the base has a merge queue | `GET projects/{id}`, `GET merge_requests/{iid}`, its pipelines as `checks_at` reads them; with none at a settled head and none skipped there, `GET projects/{id}/pipelines?per_page=20`; then `PUT merge_requests/{iid}/merge` with `squash` and `sha` and no `auto_merge`, or `POST merge_trains/merge_requests/{iid}` where the repo has a merge train; a project answer with no `merge_trains_enabled` merges nothing and is answered `Refused`, left to a person (#9289) | strict; a failed read waits | same |
| `Requests::request_auto_merge` | no caller since ADR 0051's amendment of 2026-10-13 (a save merges its request itself); kept on the seam with its contract cases | GraphQL `enablePullRequestAutoMerge` with `expectedHeadOid` | `PUT merge_requests/{iid}/merge` with `auto_merge` where `GET metadata` says 17.11 or later, else `merge_when_pipeline_succeeds`, and `sha`, only while a pipeline runs; a repo with merge trains below 19.1, or on an instance that does not say, `POST merge_trains/merge_requests/{iid}` with `auto_merge` (17.11 or later) or `when_pipeline_succeeds`, `squash` and `sha`; a project answer with no `merge_trains_enabled` asks nothing and is an error, left to a person (#9289) | strict | same |
| `Requests::lands_through_queue` | `purlis change land` (ruling Q16) | GraphQL `pullRequest.isMergeQueueEnabled` | `GET projects/{id}`, its `merge_trains_enabled`; absent (a Developer token on gitlab.com Free, as the live run of 2026-12-08 found) is refused, never read as no: a train is Premium, and nothing a Developer can read proves there is none | strict | same |
| `Requests::merge_at` | `purlis change land` (ADR 0060 D3) | `PUT pulls/{n}/merge` with `merge_method`, `commit_title`, `commit_message` and `sha` | `PUT merge_requests/{iid}/merge` with `squash`, `sha` and `merge_commit_message`, **never** `merge_when_pipeline_succeeds` or `auto_merge` | strict | same |
| `Requests::enqueue_at` | `purlis change land` (ruling Q16) | GraphQL `enqueuePullRequest` with `expectedHeadOid` | `POST merge_trains/merge_requests/{iid}` with `squash` and `sha`, no `auto_merge` | strict | same, except the method (below) |
| `Requests::checks_at` | `purlis change show` and `land` | check runs **and** commit statuses at the sha, each read whole (every page, up to a thousand; more is `UNKNOWN`, and so is an answer that does not say how many there are) | the request's pipelines at the sha, every one judged: of one source on one ref the newest decides, and one failed among them is `FAILED` | strict, `UNKNOWN` on failure | same, by design |
| `Requests::open_on_branch` | `gl-refresh` | `GET pulls?state=open&head={o}:{b}&per_page=1` | `GET merge_requests?state=opened&source_branch=…&per_page=100`, the repo's own only | permissive | same (fixed here) |
| `Requests::ci_word` | `gl-refresh`'s callers that want only the word: `ci_at`'s word | as `ci_at` | as `ci_at` | permissive | same |
| `Requests::ci_at` | `gl-refresh` (#8855): the word and the commit it is about, recorded as the entry's `sha` | GraphQL `statusCheckRollup.state` (5 values) and the ref target's `oid`, in the one query | `GET pipelines?ref=…&per_page=1`, its `status` (13 values) and `sha` | permissive | same; GitHub's query asks `oid` beyond what Python asked (#8855) |
| `Requests::open_mergeability` | the merge watch's round (#8855), at most once a round, on a changed list, a request no read has seen, or the backoff of one left in Conflict or not worked out | GraphQL `OpenMergeability`: `repository.pullRequests(states: OPEN, first: pr::OPEN_MERGEABILITY_LISTED, orderBy: UPDATED_AT DESC)`, each node's `number`, `mergeable` and `headRefOid` | refused, not sent: GitLab's list of merge requests already says how each merges (D28.32) | strict: an answer with no list is an error, never an empty one | GitHub only |
| `Requests::keep_images` | Attach browser proof, from a chat's browser timeline (#2026), with the person's purlis sign-in only | `GET git/ref/heads/purlis/browser-proof/pr-{n}` (a `404` is a first proof); `GET git/commits/{sha}` (at most one parent) and `GET git/trees/{tree}` (not truncated, only `browser-proof-<n>.png` blobs of mode `100644` at the top, else refused before anything is written); then `POST git/blobs` per picture (base64); `POST git/trees` with `base_tree` and the pictures; `POST git/commits` (no parent on a first proof); `PATCH git/refs/…` with `force: false`, or `POST git/refs`; each picture shown from `https://{host}/{o}/{r}/raw/{commit}/{name}` | `POST projects/{path}/uploads`, one `multipart/form-data` file per picture; each shown from the answer's `url`, taken only as `/uploads/<32 hex>/<the name sent>` | strict | same, except where the pictures are kept: GitHub has no API for a comment's attachments |
| `Requests::comment` | Attach browser proof (#2026) | `POST issues/{n}/comments` with `body`; its `html_url` | `POST merge_requests/{iid}/notes` with `body`; the request's page at `#note_{id}` | strict | same |
| `Capabilities::support` | the fallbacks of ADR 0070 §2 | epics and an issue's own status are never there; sub-issues, dependencies, boards, iterations and close reasons are there on github.com's instance; issue types and a merge queue ask `GET users/{owner}` (FG-2): a personal account has neither, and an organisation's repo on github.com has issue types; everything else is not asked yet | epics, iterations, boards, child items, blocking links, work item types, close reasons and an item's own status are there on gitlab.com's instance; of a gitlab.com group or repo, the Premium ones ask `GET namespaces/:id`'s `plan`; of a self-managed instance, they ask `GET metadata` (version, edition) and `GET license` (an administrator's answer) | never yes unasked; a probe with no answer is `Unknown` | same, except an issue's own status, which GitHub never has (its boards' instead) |

### `purlis change push`

`purlis change push <slug>` is the first change verb that writes to a forge (ADR 0060, #471).
For each member it reads the forge, the repository path and the HTTPS push URL from the
member's own repo's `origin`, and prints every repo, branch and destination before it pushes
anything. Each push is `git push <https-url> <commit>^{commit}:refs/heads/<branch>`, through
the forge CLI's credential helper and nothing else: no `+`, no `--force` of any spelling, so it
can only create the branch or fast-forward it. The push's own command line turns off tags,
push options and submodules. The destination printed is the one git pushes to: a repo whose
git config would send the push elsewhere is refused, and the setting is named. It commits
nothing, and it pushes a repo whose `[repos.<name>] mode` is `off` too (ADR 0051, amended by
ADR 0060 D4).

Then `by_head` finds the member's request in any state. When there is none, `open_or_update`
opens one into the repo's default branch, titled `<slug>: <repo>`, with the change's `why` and
an empty cross-link block as its description. Last, every request's description is read
(`body`) and the block between purlis's two markers is replaced with one that names every
member's request, `—` for a member purlis could not reach. A description that is already
current is not written (`set_body`), so a second run asks the forge nothing new. purlis writes
only between its markers: a description without exactly one pair of them outside a code fence
(a fence closes only on its own kind) is left alone and named, and everything outside the block
keeps its line endings. The markers are the Python charter's, to the byte.

A row names its request the way the forge rendering the description resolves it: a reference
(`acme/widget#7` on GitHub, `acme/plat/widget!7` on GitLab, the full group path) for a request on
the description's own host, and the request's URL for one on another host. A reference is
looked up by the forge that renders it, so `acme/widget#7` in a GitLab description is GitLab's
issue 7 of a GitLab repo `acme/widget`, and a self-managed GitLab beside gitlab.com is a
different host too.

**On GitLab** (GL-3b), the same steps are GitLab's merge request calls in the table above. A
merge request in any state from the repo's own branch is adopted, a draft included: only
its `description` is written, so it stays a draft and keeps its title. One from a fork with the
same branch name is never adopted, written or merged; purlis opens the repo's own. A
`"description": null` holds no block, and is named like any description without one. A
self-managed GitLab is pushed to and asked at the host `charter.toml` declares for it.

One member's failure costs only that member. A member that is not a repo in the workspace is
refused by name. The exit is 1 when any member was not pushed, opened or written, as the Python
charter answered, and 2 only when the whole command is refused.

### `purlis change land`

`purlis change land <slug> --repo <name>` merges one member of a cross-repo change (ADR 0060
§2–§4 and D3, ruling Q16, #472). It is the one change verb that merges, and it is attended
only: `floorguard::PUBLISH_FORGE` refuses it from a run nobody is watching, as it refuses
`gh pr merge`.

The gates come first, each refusal its own sentence and exit 2: one member named (`--repo`
once), not by rebase; a member with a clone here and an open request (`by_head`); every member
it `needs` landed, which is the forge reporting the blocker's request merged and purlis having
landed it: a landing-log line whose commit the clone's default branch (its `origin/` tracking
ref, else the local branch) still holds, or a pending landing found merged at its head, which is
logged then; and the checks `PASSED` at the request's head
(`checks_at`), never at another commit.

Then `lands_through_queue` decides the call. On GitLab a repo whose answer has no
`merge_trains_enabled` (a token that cannot read its settings, a tier that does not report
trains) is refused and nothing is merged: a direct merge there could skip a train. The one
exception is an instance whose `GET metadata` says `enterprise: false`: the Community Edition
has no merge trains, so the repo lands with none. gitlab.com, Free included, says it is the
Enterprise Edition, and its requests stay with a person.

**Before the call, a pending landing is written** (`changes/log/pending/<device>.jsonl`, clone
state): the request, the head, `direct` or `queue`. It is purlis's evidence that it started
this landing, and a later `land` records a merge it did not see happen only on that evidence.
A refusal moves it to `refused`, so a later merge of the same head by somebody else is never
taken for purlis's.

- **No queue:** `merge_at`, now, pinned to the head whose checks were read. GitHub's `sha` and
  GitLab's `sha` make the forge refuse a head that moved, and purlis, reading the request
  again, names the move. The landing commit's message is purlis's, so it carries
  `Charter-Change: <slug>`. purlis never asks for auto-merge here: on GitLab
  `merge_when_pipeline_succeeds` (or `auto_merge`) would merge whatever head the branch has when
  a later pipeline passes. A GitLab that answers by setting it anyway has it cancelled at once,
  the cancel confirmed by reading the merge request again, and the landing refused; a cancel
  that fails is `MergedAt::Later`, kept as `merge-later` in the pending landing, and doctor names
  it. After the merge the request is read again, and only a request the forge reports merged,
  at that head, gets a line in the landing log. When that read-back fails, the next `land`
  finds the merge and records it.
- **A merge queue or merge train:** `enqueue_at`, pinned the same way (`expectedHeadOid`,
  `sha`), and with no `auto_merge` on GitLab, so the merge request is added now or refused. The
  queue runs its own checks and merges it later, so nothing is logged then. A later
  `purlis change land` of the member finds the request merged at the pending head and records
  the landing. A request merged with no pending landing of purlis's is never recorded, and as a
  blocker it is refused as merged outside purlis. A queue writes its own merge commit message
  on both forges, so these landings carry no trailer. GitHub's queue merges by the method its
  rule sets, so `--squash` is not purlis's to choose there; GitLab's train takes `squash`
  (`Kind::queue_takes_squash`).

### From the changes view

The changes view's **Push** and **Land** buttons (#474) call the same functions in two steps,
so the window can ask first. The question does nothing outward: `push::destinations` reads each
member's repo, branch and its commit, destination and request base from its clone, and
`land::verify` runs every gate above and names the request, the head its checks passed at, and
whether it merges now, goes into the queue, or is only recorded. It writes no pending landing
and asks no merge. The yes hands that answer back to `push::push_confirmed` or
`land::land_verified`, which take every gate again and refuse, before anything is pushed or
merged, when what they find is not what the operator confirmed (a destination or a branch's
commit changed, a head moved, a queue appeared). Everything else, the pinning and the pending
landing included, is the CLI's path unchanged.

### `purlis change revert`

`purlis change revert <slug>` (ADR 0060 §8, #473) asks no forge at all, so it is the same for a
GitHub member and a GitLab one. It seeds a new change, `revert-<slug>`: in each member the
landing log records, it branches `change/revert-<slug>` off the default branch (its `origin/`
tracking ref, else the local branch) and runs `git revert` of the logged commit there, with
`-m 1` only when git says the commit has two or more parents. The revert reaches a forge only
when someone runs `purlis change push` and `purlis change land` on it, through the same gates and
the same attended-only floor as any change. A request merged with no landing-log line is named
as a person's to revert; purlis does not guess its commit from the forge or a branch. Run
again, it seeds only the members it has not seeded yet.

**Not behind the seam, and why:**

| Call | Where | Why |
|---|---|---|
| `gh auth status` / `glab auth status` | `Forge::check_auth`, the CLI transport's own check | It asks whether the transport can speak as someone, not the forge anything. The native transport answers it from its own sign-in |
| `gh auth git-credential`, `glab`'s helper | a clone's git credential helper | Git's own credential path is not part of the seam (ADR 0070 §4, #752) |
| `gh auth status` / `glab auth status`, from the first run | the app's first run, through `Forge::check_auth` | The same check as the first row, asked of each forge whose CLI is installed |
| `gh …` and `glab …` in a chat's own commands | the guard tables (`personagate`, `proseguard`, `floorguard`, `heredoc`, `leakguard`) | They decide whether a chat's command asks first or is refused. purlis sends nothing through them. Their parity between the two CLIs is #1068 |

**Work items beyond `create` and `read`.** Each forge's native client has its work items as that
forge has them, crate-private, with recorded-request tests (`src/forge/github/work.rs`,
`src/forge/gitlab/work_tests.rs`). Both forges' reads reach the seam through `WorkItems::read`
(FW-6a, #733; FW-6b, #734); the writes join the `WorkItems` area as their first callers (the
work view, FW-9; the item cache, FW-7) need them (#1202):

| Concept | GitHub | GitLab |
|---|---|---|
| An issue: read, list, create, update | `repos/{o}/{r}/issues` | `projects/{id}/issues` |
| A child item | sub-issues | a GraphQL work item's parent |
| Blocked by | issue dependencies | issue links, `blocks` |
| Milestones | `repos/{o}/{r}/milestones`, with their issue counts | `projects/{id}/milestones`, their issue counts from `projects/{id}/issues_statistics?milestone=` |
| Types | issue types | a work item's type (`Issue`, `Task`, `Incident`, …) |
| Epics | — | a group's work items of type Epic, over GraphQL: listed, made, and given an issue as its hierarchy parent (Premium; v4's deprecated epics API is not used, #1032) |
| Iterations | a Projects v2 iteration field | `groups/{id}/iterations`, an issue's own (Premium) |
| An item's own status | — (a board's `Status` only) | a work item's status (Premium, GitLab 18.1) |
| Boards | a Projects v2 board, its items and fields | a repo's boards and their label lists |
| Pipelines | — (checks are `Requests::checks_at`) | `projects/{id}/pipelines` |

### Gaps the audit found

Fixed in this audit, each with a case in `tests/it/forge_contract.rs`. The first two move purlis
away from what the Python charter answered, on purpose (ADR 0046):

- **Two GitLab pipeline statuses were unread.** GitLab 19.4 lists thirteen (`doc/api/pipelines.md`,
  the `status` filter), and purlis, like Python's `gitlab._CI_MAP`, mapped eleven.
  `waiting_for_callback` is now `pending` on the status line, `RUNNING` for `change show`, and a
  pipeline auto-merge waits for. `canceling` is now `canceled` and `FAILED`.
- **The GitLab status line could show a fork's merge request.** `open_on_branch` took the first
  open MR whose source branch had that name, while `by_head` and `open_or_update` keep only the
  project's own (`source_project_id == target_project_id`). It now reads a page of a hundred and
  keeps only the project's own, as GitHub's `head={owner}:{branch}` already does. Python asked
  for one MR (`per_page=1`); the pinned argv test moved with it.
- **A GitHub Enterprise Server never ran the native contract.** A self-managed GitLab did. Every
  case now runs on a GitHub Enterprise Server too (`github_self_managed`).
- **A GitHub ruleset that protects a branch was not read as a protected branch.** GitHub refuses
  that push with `GH013` and a branch-protection rule line, "Changes must be made through a pull
  request" or "Cannot update this protected ref". Neither matched a protected-branch signature,
  so the save said only "push failed". GitLab's protected branch already matched. Those two
  lines are now recognised like GitHub's `GH006`. `GH013` alone is not, because GitHub also
  uses it to refuse a secret or a file a ruleset forbids, and that is not a protected branch.
- **Nothing showed that the network log masks every call.** It is now checked for every recorded
  call on both forges.
- **A GitLab user namespace could not be discovered** (gap 1, #803). `owned` asked only
  `groups/{owner}/projects`, which answers `404 Group Not Found` for a user. It now asks
  `users/{owner}/projects` (`doc/api/projects.md`) on that answer, as GitHub falls back from the
  org endpoint to the user one; any other refusal still fails. Python asked only the group, so
  a user namespace that failed there is now discovered (`gitlab_user_namespace`).
- **GitLab listed repos shared into the group** (gap 2, #804). `groups/:id/projects` defaults
  `with_shared` to `true` (`doc/api/groups.md`), so a repo another namespace shared with the
  group was discovered as if it were the group's. purlis now asks with `with_shared=false`,
  which matches GitHub's organisation listing; Python did not, and the pinned argv test moved
  with it (`gitlab_shared_projects`).
- **A save did not say a merge train took its merge request** (gap 3, #805). purlis sends
  `auto_merge` where the instance's `GET metadata` says GitLab 17.11 or later, and the
  deprecated `merge_when_pipeline_succeeds` anywhere else, an instance that did not say
  included: a GitLab older than `auto_merge` ignores an unknown parameter and would merge at
  once (`gitlab_auto_merge_flag`). A repo with merge trains joins its train and the save says
  so (`gitlab_merge_train`): from 19.1 through `auto_merge` on the merge call, and below 19.1,
  or where the instance does not say, through `POST merge_trains/merge_requests/{iid}` with
  `auto_merge` (17.11 or later) or `when_pipeline_succeeds`, since the merge call merged past
  the train before 19.1. A 400 or 404 from that API leaves the merge request open for a
  person. Both saves, the project's and a workspace repo's, say the merge request joined the
  target branch's merge train (`a_pr_mode_save_keeps_one_pr_open_from_the_save_branch.rs`,
  `a_repo_is_saved_by_its_mode.rs`).
- **`purlis report` was outside the seam** (gap 5, #806). It searched and filed with `gh
  search issues` and `gh issue create` under whatever login `gh` held. It now searches through
  `WorkItems::search` and files through `WorkItems::create` on github.com, with purlis's own
  sign-in, for the person in the window only (`signin::signed_in_backend`): its CLI route is
  refused, so it never falls back to `gh`. A `purlis` command holds no sign-in (ADR 0070 ruling
  5), so from a terminal a report is drafted, shown and checked against its digest, and filed
  through the prefilled link (`a_report_is_filed_only_with_the_purlis_sign_in.rs`).

Open, each filed:

4. **No recording captured from a live forge** (#742). The native contract runs on each forge's
   own instance and on a self-managed one, but every run replays the forge's documented answers.
   The live nightly (FG-4, below) now runs the same cases against github.com and gitlab.com;
   re-recording from what it sees, and the self-managed GitLab, are FW-15's.
5. **A request-mode save on GitLab says "pull request"** (#1067). The project's and a repo's
   `pr` and `pr-merge` saves, their doctor rows and alerts, and the app's saving view name a
   merge request `pull request #12`. The changes view already says what each forge says.
6. **The guard tables treat the two forge CLIs unevenly** (#1068).

## Forge accounts and a token sign-in (#1814)

`forge::accounts` is this machine's account store (ADR 0077 §6–§8). Settings › You › Accounts
lists it, and its **Sign in with a token** dialog (also the welcome's "Sign in") adds to it:

- **On any host.** github.com, gitlab.com, a GitHub Enterprise server or a self-managed GitLab:
  the person picks the forge, gives the host (a full host name, `https://` and a port allowed)
  and pastes a token. The dialog lists the scopes and opens the forge's own token page with
  them filled in: `repo` and `read:org` for a GitHub classic token, `api` for GitLab.
- **Checked before anything is kept.** One request, over the native transport with the pasted
  token: `GET /user` on GitHub, whose `X-OAuth-Scopes` header lists a classic token's scopes (a
  fine-grained token's answer has none, and it is taken with its scopes unknown); `GET /user`
  and `GET /personal_access_tokens/self` on GitLab. A token missing a scope is refused with the
  scope named; a refused token, a host that is not that forge, and a bad host each get a
  sentence that says what is wrong. No sentence ever repeats the token: each token is
  registered with the log's redaction by its value from the moment it is pasted, so a token
  with no recognisable prefix is caught too.
- **Kept in two places, the token in one.** `<config>/forge-accounts.json` lists the account
  (id, forge, host, login, `pat`, signed in, scopes); the token is the keyring item
  `purlis/@forge/<host>/<id>`, never a vault entry.
- **Sign out** deletes the keyring item and the account. A pasted token is not revoked at the
  forge: the person deletes it there, and the row says so.
- **Only the window signs in or out.** Each act takes the host's scope, which a chat's process
  is refused, and the `purlis` binary names none of them
  (`tests/it/a_signed_in_forge_token_never_reaches_a_chat.rs`).

## Signing in to GitHub through the browser (#729)

On github.com a person signs in without handling a token: **Sign in with GitHub**, on the same
two surfaces, beside the token. It is the OAuth device flow (RFC 8628) through purlis's own
registration (ADR 0077 §1 and §3, as amended 2026-10-12):

- **The registration is compiled in** (`forge::registration`): github.com's OAuth app and
  gitlab.com's OAuth application, each by its public client id. There is no client secret, in
  the binary or anywhere else. A registration answers for its own host only, so a GitHub
  Enterprise server or a self-managed GitLab has no browser sign-in and takes a token.
- **A code, and GitHub's own page** (`forge::device`). purlis asks
  `https://github.com/login/device/code` for a code with its client id and the scopes `repo` and
  `read:org`. The window shows the code and offers to open GitHub's page in the system browser;
  the code is shown there and nowhere else. A page that is not HTTPS on github.com itself is
  refused. purlis then polls `https://github.com/login/oauth/access_token` no faster than
  GitHub said, slower each time GitHub says `slow_down`, until the code is confirmed, refused or
  lapses. Each of those ends in a sentence that says what to do next, and Cancel stops the
  polling. Nothing of a flow is stored.
- **The same account store.** What GitHub granted is checked as a pasted token is (`GET /user`)
  and kept as the account's keyring item, `purlis/@forge/github.com/<id>`, with the method
  `device`. The item then holds the access token with its refresh token and expiry, written
  together. Signing in as a login that already has an account on that host signs that same
  account in. A sign-in is one forge, one host and one login, and is never used on another host.
- **Renewed before it expires** (`forge::refresh`). GitHub's token lasts eight hours and its
  refresh token six months. When a request is about to be sent with less than five minutes
  left, the window's process trades the refresh token for a new pair first, with the client id
  and no secret, and writes the pair in one write. Only that process refreshes, one refresh at
  a time, and it renews before starting a git that will ask the credential helper, which never
  refreshes. GitLab's grant is renewed the same way, at its own token endpoint.
- **A refresh GitHub refuses ends the sign-in, and says so.** The account stays listed, signed
  out, with nothing in the keyring. The request that needed it fails with a sentence naming the
  account and where to sign in again, and the window draws a Notice with **Sign in again**. It
  is never retried under another account or through `gh`. A forge that cannot be reached ends
  nothing: the token is used while it lasts. Neither does an answer that is not the forge's
  refusal of the grant: a rate limit, a refusal from a proxy on the way, or OAuth's own
  `temporarily_unavailable` or `server_error`. Only an OAuth `error` other than those, or a bare
  400 or 401 from the token address, ends a sign-in, because ending one cannot be undone.
- **Sign out cannot revoke it at GitHub**, which needs a client secret purlis does not have.
  The keyring item is deleted, the token lapses within eight hours, and the row says where on
  GitHub to revoke purlis now.
- **Sign out revokes it at gitlab.com** (`forge/revoke.rs`), with the client id and no secret,
  after the keyring item and the account are gone from this machine. If GitLab cannot be asked
  or will not, the sign-out stands and the row says where on gitlab.com to end the token. A
  pasted or imported token is never revoked.
- **Each request is in the network log** by its host and path, and never its form or answer.


## The browser sign-in to gitlab.com (#730)

`forge::pkce` is the authorization code flow with PKCE (ADR 0077 §1 and §3), and
`forge::loopback` is the listener its redirect comes back to. **Sign in with GitLab** runs it,
in the window's process only (`HostScope`):

1. A verifier and a `state` are made from the system's random source, 32 bytes each. Neither
   is stored, and neither prints.
2. The listener binds the first unused of `127.0.0.1:47823`, `:47824` and `:47825`, the three
   redirect addresses the application registered (`forge::registration`). With all three in
   use, the sign-in stops with a sentence naming them. It never uses another port.
3. The person's own browser is sent to `https://gitlab.com/oauth/authorize` with the client id,
   that redirect address, `scope=api`, the `state` and the verifier's S256 challenge.
4. The listener takes one `GET /purlis/signin` whose `state` matches, in constant time, answers
   a fixed page ("You can return to purlis"), and is closed. A request that is not that one is
   refused with a fixed page and changes nothing. No answer repeats anything a request said.
5. The code is posted once to `https://gitlab.com/oauth/token` with the verifier and no secret
   (`forge::oauth`), and the grant is kept as the account's keyring item, with its refresh
   token and expiry, by `accounts::sign_in_with_grant`. The account's method is `pkce`.

It stops on Cancel, after five minutes, and when the redirect says the person declined, each
with its own sentence. A self-managed GitLab has no registration and signs in with a token.
The token is refreshed before it expires by `forge::refresh`.

## The git the window runs (#752)

`forge::gitcredential` is purlis's own git credential helper (ADR 0070, amended 2026-10-12). A
save, a fetch, a push or a clone the window runs, on a host you have a signed-in account on,
asks it rather than the forge CLI, so the window's git needs no `gh` or `glab`:

- **Named on the command line only.** The window marks the thread its git runs on
  (`as_the_window`), and `helper_for` then names the app's own binary, started again with
  `purlis-git-credential`, the config home and the account's id. Nothing writes it into a
  clone's, a worktree's or your global git config. A git the app runs for a chat (a brokered
  call) never gets it, and the `purlis` command never names it.
- **The only helper.** The network rule's empty `credential.helper` comes first, so a helper
  configured anywhere else, Apple's system-wide `osxkeychain` included, is never asked to store
  the token.
- **It answers `get`, and only that.** Over HTTPS, for the host of the account the window named,
  with the login (GitHub) or `oauth2` (GitLab) and the token from the account's keyring item.
  `store` and `erase` get nothing: the token stays in the account store. Started in a chat's
  process tree, it refuses and answers nothing. The host it checks is the one git connects to:
  a repository's own config cannot rewrite the address or route the connection
  ([git-policy.md](git-policy.md)), so the host git asks about is the host it reaches.
- **A host and its port are one server** (#1850). An account signed in on `git.example.com:8443`
  serves a project got from `https://git.example.com:8443/…`, and an account on another port
  of the same host, its default one included, is never used for it: that clone keeps the
  person's own git login. The port is matched as written, so `:443` is not folded into the
  host. A forge declared on a port (`host = "git.example.com:8443"` in a `[[forge]]` block) is
  the forge of an HTTPS remote on that port and of no other (#1864), so saves and fetches of a
  project or repo there sign in with that port's account, held to the recorded remote below. A
  remote on the host's default port, another port, or SSH is not that forge's.
- **An automatic save pushes only to the remote recorded for the clone.** The window records
  the remote it cloned from (a workspace repo, or a project from Get a project, by its URL or
  from your repos, over HTTPS or SSH), or that you saved to from the window, in your config home
  (`push-remotes.json`), which no chat can write. An automatic save (after the quiet period, at
  a session's end, at quit or at launch) gets purlis's helper only when the clone's remote is
  still that one. With another remote recorded, it commits locally, does not push, and says
  that the remote changed since purlis last saved it. With none recorded yet, it pushes with
  the forge CLI's helper, as before, and records nothing: an automatic save never trusts a
  remote on first use. Saving the project from the window confirms the remote it pushes to and
  records it; saving a workspace's repo from the window does so only for a repo that has a
  record already, so a repo made outside purlis is never trusted as a side effect of a Save.
- **A repo made outside purlis is trusted by the person's own press.** Each workspace repo with
  a remote on a forge the project knows and no record (one cloned in your own terminal, or
  before the record) stands as a Notice in the project, *Clone made outside purlis*, naming its
  folder, saying purlis did not clone it and naming the one address its remote names. *Trust
  this clone* records it at exactly that address, and is refused with a sentence when the
  remote changed since the Notice showed it (`forge::gitcredential::vouch`). A repo whose
  remote names more than one address has no *Trust this clone*: it says to give origin one
  address first. Dismiss hides it until its remote changes.
  What is said of such a clone (#7196): `purlis clone` says, for a github.com remote, that no chat's
  gh gets an Agent identity token for it, that a chat already running will not pick one up until it
  restarts, and names *Trust this clone*; a chat's own `purlis clone` says it in the command's
  output. A chat that mints is told at its start (`apptoken::unrecorded_note`), and a gh that
  fails in one is told, after its own output, which clone it was in
  (`apptoken::unrecorded_here_note`). Nothing is refused: a gh run there that names a recorded
  repo (`gh -R`, `gh api repos/…`) gets that repo's token as before. No `purlis` command records a
  clone: only the press does, so no chat can widen what it mints for.
  **Not covered:** a clone made after the chat started (it is in no chat's token, and nothing
  tells the chat), an origin with several URLs or none, and a clone whose `.git` is in the chat's
  grants (the mint leaves it out, as it does the others); none of these is told at the start.
  All of them are one ask too, *Trust these clones*, no chat's, listed in Asks however many
  there are (R-336, `windowonly::look_at_clones`); nothing is trusted before the person answers.
  It leaves out a clone a live chat made or can write (its git directory is inside a chat's
  writes, so no mint counts it), a clone whose remote names several addresses, and a clone a
  chat's own *Trust this clone* already asks for, so each clone is asked for once (Q257).
  `purlis doctor` lists the clones in its `unrecorded clones` row, and names one whose remote
  names several addresses with the fix: give origin one address. `purlis doctor --fix
  move-into-repos` moves clones and trusts no new one: the purlis binary holds no host scope
  (Q260), so it asks nothing, and one line names the clones it moved that purlis has no record
  of and says to trust them in purlis's window, in Asks › Trust these clones. A clone purlis has
  a record of keeps it through the move, since the record is kept by the clone's path, while its
  remote is the one it was recorded at.
- **A fetch is held to the same remote** (#1851). The fetches and pulls the window's git makes
  by the remote's name (auto-save's fetch, a repo sync, a restore's pull, and the fetch after
  purlis merges a save's request itself, #1864) get purlis's helper only when every address the
  clone's `origin` names, its URLs and its push URLs alike, is the recorded remote. With another, nothing is fetched, and the Saving view asks about the
  remote as it does for a push. With none recorded yet, the fetch gets the forge CLI's helper,
  as a push does: a fetch never trusts a remote on first use either.
- **One remote, one address.** A push is signed in only when the clone's `origin` pushes where
  it fetches from: a push URL of its own that names another place stops the save from pushing
  with purlis's sign-in, confirmed or not, until `origin` has one address again.
- **A changed remote asks which one** (#1852, D-254-6). The Saving view shows a Notice that
  names both remotes, the recorded one and the clone's own now, with *Save to B and remember
  it*, which records the new one and saves, and *Keep A*, which points the clone's `origin`
  back at the recorded remote over HTTPS, with no push URL of its own, and saves. Either way
  the next automatic save does not ask again.
- **A clone with no recorded remote says so** (#1848). On a machine with no forge CLI, an
  automatic save of a clone purlis has no remote recorded for (one cloned before the record)
  commits locally and says to trust it in the window, rather than failing on a sign-in that is
  not there. For the project, the Saving view asks the same as a Notice naming the remote, and
  its *Save once from here* records that remote and saves; a workspace's repo is trusted from
  its *Clone made outside purlis* Notice instead. It is never recorded silently on an
  automatic save, even when its host has a signed-in account: a remote a chat rewrote before
  the first save would be trusted.
- A host with no purlis account keeps the forge CLI's helper, as before.

## The native GitLab client (FW-2b)

GitLab's native transport is the same `Http` as GitHub's, speaking GitLab's dialect:

- **Where it asks.** `https://<host>/api/v4` for REST and `https://<host>/api/graphql` for
  GraphQL, on gitlab.com and on a self-managed instance alike (`ApiRoot::gitlab`). The token is
  sent as `Authorization: Bearer`, which GitLab takes for a personal, group or OAuth token, with
  `Accept: application/json` and none of GitHub's headers.
- **What a refusal says.** GitLab's `message`, which is an object of field errors when it
  refuses a write, or an OAuth refusal's `error_description`, followed by `(HTTP <status>)`, as
  `glab api` prints it. A `401` is `Auth`, a `403` `Forbidden`, a `404` `NotFound`, and a `429`
  with GitLab's `ratelimit-remaining: 0` or a `Retry-After` is `RateLimited` with
  `ratelimit-reset` as its reset.
- **Conditional reads.** GitLab answers a read with a weak ETag (`W/"…"`) and a `304` to it, so
  a repeated read is answered from the same per-account ETag store GitHub's is.
- **What it can do** (`Capabilities`). gitlab.com has epics, iterations, boards, child items,
  blocking links, work item types, close reasons and an item's own status, said of the
  instance. Whether one group or repo has them turns on its plan: epics, iterations, blocking
  links and work item status need Premium, and a close reason other than a duplicate is a
  status's category. FG-2's plan probe (#802) asks `GET namespaces/:id`, whose `plan` GitLab
  shows to the namespace's owners: a Premium or Ultimate group has those four, a Free namespace
  has none of them, and a plan shown to no one, or a personal namespace's, stays `Unknown` and
  takes its fallback. A self-managed GitLab shows its version and edition to any signed-in
  account (`GET metadata`) and its licence to an administrator only (`GET license`). Its
  Premium capabilities, said of the instance, are answered from those: the Community Edition,
  or a licence below Premium or expired, has none; an Enterprise Edition licensed Premium or
  Ultimate has them, and a work item's status from 18.1. A licence the account may not read
  leaves them `Unknown`, and so does everything else there. Each question asks again: nothing
  is kept between questions yet. `read` asks a work item's status (GitLab 18.1) only where
  `ItemStatus` is there; elsewhere the item's status is its boards', and `closed_as` is filled
  only from a duplicate marking, which a caller shows only where `CloseReasons` does not take
  its `Hidden` fallback.
- **Work items** (`src/forge/gitlab/work.rs`; reads mapped by `src/forge/gitlab/read.rs`, FW-6b):
  issues, blocking links, child items and their parent (GraphQL work items), milestones, epics
  and iterations (Premium), boards and their label lists, and pipelines. A read takes an issue's
  epic as its hierarchy parent, a group's work item; the v4 epic writes move to work items with
  their first caller (#1202). A label with a comma is refused, because GitLab reads it as two.
- **The network log** lists a GitLab path by position: the id after `projects` or `groups` is
  one `{}`, whether it is a number or a full path, encoded (`acme%2Fapi`, as purlis sends it)
  or not (`acme/sub/api`, up to the next word GitLab puts under a repo or group); the segment
  after a collection word (`issues`, `merge_requests`, `epics`, `links`, …) is an id, masked
  however it is spelled.

## The request budget per account (FW-4)

Every call a `route::Resolver` resolves for a caller naming an account is admitted and counted
by that account's meter (`src/forge/budget.rs`), on the native route and the CLI route alike.
Nothing sends with a purlis sign-in token without it: only the resolver builds the native
transport outside tests (`tests/it/only_the_resolver_builds_the_native_transport.rs`). A call that
names no account, or one sent through `Forge::backend()` with no resolver, goes over the CLI with
the CLI's own login, not a purlis account, and has no budget. A chat's or a `purlis` command's
call that names an account takes the CLI route (ADR 0070 §4), so it spends the CLI's login too,
counted against the account it named.

**Nothing in the app drives the poller or the meter yet.** The window builds no resolver and
polls nothing until FW-7 (#735) wires its state into `forge::poll` and keeps the budgets where
doctor reads them; until then the `forge budget` rows appear only once something has sent as an
account.

- **What counts, per forge.** GitHub does not count a `304 Not Modified` to an authorized
  conditional request against its primary rate limit ("Best practices for using the REST API").
  GitLab counts every request: its rate-limit pages (`user/gitlab_com/rate_limits`,
  `administration/settings/user_and_ip_rate_limits`) throttle API requests and make no exception
  for a `304`. So a conditional read that finds nothing new costs nothing on GitHub and one
  request on GitLab. A call with no status (the CLI, a timeout) is counted.
- **purlis's allowance** is 1,000 counted requests an hour per account, a fifth of GitHub's
  5,000 an hour for a signed-in user. Once it is spent, a background call is held back until the
  hour turns (`RateLimited`, with the hour's end as its reset); a call a person is waiting on is
  never held back. A chat's or an MCP call is admitted as background whatever its priority:
  only a person can be waiting, so a looping agent is held back too.
- **Polling** (`src/forge/poll.rs`) is conditional `GET`s only, through the native transport's
  ETag store. An open Work view polls every minute, a visible workspace every five, anything
  else every fifteen, and nothing polls while every window is hidden. However many watches an
  account has, they are spread to at most 900 requests an hour, counting a `304` as sent:
  GitLab counts it, and GitHub's secondary limits count requests whatever their answer. Below a
  fifth of the forge's own limit remaining (`x-ratelimit-*` on GitHub, by
  `x-ratelimit-resource`; `ratelimit-*` on GitLab), every interval is four times longer.
- **Shown in `purlis doctor`** as one `forge budget` row per account: the hour's counted
  requests against the allowance, how many were sent and how many were `304`s, and what the forge
  says is left. The meter keeps it in the machine tier, `<config>/forge-budget/<account>.json`.
- **The CLI route has no rate-limit reading.** `gh api` and `glab api` print no headers without
  `--include`, which would change every argv the recorded behaviour pins (ADR 0046), so a CLI
  call is counted but tells the meter nothing of the forge's limit.
- **Pinned by** `tests/it/a_fifty_request_workspace_polls_inside_its_budget.rs`: fifty open
  requests in two repos, polled for an hour of a virtual clock against a stand-in forge that
  changes, stay under 1,000 requests as each forge counts them.

## The live nightly (FG-4)

`.github/workflows/forge-live.yml` runs the contract suite's cases, the same ones the recordings
answer, against a real github.com repo and a real gitlab.com repo, every night, through the
native transport (ADR 0070 §7, the live run). The cases ask about a scene (`tests/forge_contract/
scene.rs`), not literal names, and the live run reads the scene's numbers and commits from the
fixture when it starts. It never gates a pull request; a red night keeps one issue open.

The cases that do not run live are listed, each with its reason and the ticket that will run
it, in `NOT_LIVE`: eight on GitHub and nine on GitLab since G3b (#8842). Each case that would land,
queue or comment on the fixture's one open request runs on a request opened per run instead
(A7b on GitHub, G2 on GitLab), but for GitLab's `enqueue_at`, whose merge train is Premium.
`read` and `search` need fixture issues and a board (A8), the repo and fork cases need rights
the token is not given (#8845), and GitLab's `annotations` needs more of its fixture (#8842).
`lock_facts` (G6b) waits on both forges for a fixture lock for it to read (#8842).
GitHub's `update` waits for an issue and a milestone made per run there (#8841). A forge with no
token or owner set says so in the run's summary and stops, green, and a night that tested
nothing leaves the nightly's issue as it is: only a night that tested both forges and passed
closes it.

### What the operator provisions

Nothing below exists until the operator makes it; no purlis run creates or deletes any of it.
Each forge gets a **fixture org or group**, a **machine account** with a token, and a **GitHub
environment** in `purlis/purlis` holding that token and the owner's name.

**The two environments** (Settings → Environments): `forge-live-github` and `forge-live-gitlab`.
Each one holds:

- the **secret** `FORGE_LIVE_TOKEN`: that forge's token;
- the **variable** `FORGE_LIVE_OWNER`: the GitHub org's login, or the GitLab group's full path;
- a **deployment branch policy of `main` only** ("Selected branches and tags", `main`).

Create each environment and set its branch policy **before** adding `FORGE_LIVE_TOKEN`: GitHub
creates a missing environment, with no protection at all, the first time a job names it, so an
environment made by a run rather than by hand allows every branch. Add **no required reviewers**:
a reviewer gate holds every scheduled run until someone approves it, and the nightly would never
run unattended.

The secret has one static name in every environment, so a job's runner is sent that one token
and no other secret; a computed `secrets[…]` index would send it the whole secrets context. The
branch policy is what keeps a `workflow_dispatch` from another branch, with changed test code,
from running with the token. The workflow hands the token only to the step that runs the tests,
after the build, which keeps it out of the build scripts' environment, and only that: code
running in the job can still read the runner's memory. The environment and its branch policy are
the boundary, not the step order.

| | GitHub | GitLab |
|---|---|---|
| Owner | a new org holding only the three repos below | a new group holding only the two repos below, no subgroups |
| Account | a machine account that owns no repos, an **org member** (role `member`) with the org's base permission set to **No permission**, given **Write** on `api` and `queue` only | a separate user that owns no repos, a **Developer** member of `api` only, not of the group |
| Token | a **fine-grained** personal access token, resource owner the org, repository access `api` and `queue` only, with Contents read and write, Pull requests read and write, Issues read and write, Merge queues read and write, Commit statuses read, Actions read, and Metadata read, **approved by the org** when the org requires approval: a token still pending reads public repos and is refused every write (HTTP 403, "Resource not accessible by personal access token") | a personal access token with the `api` scope; what it can reach is bounded by the account |
| Expiry | set one (90 days or less) and rotate before it by replacing the environment's secret | the same |

If a live night shows that a fine-grained token cannot answer `reachable` or `about` as an
outside reach would, the documented fallback is an outside collaborator with **Write** on `api`
and a classic token with the `repo` scope, which is bounded by the account's reach rather than by
the token. It needs the same expiry and rotation. An expired token turns the night red, and the
nightly's issue says so.

The account matters as much as the token: the `reachable` case expects the account to reach
`api` (and on GitHub `queue`) and nothing else of the owner's, and the `about` case expects no
admin rights, so neither forge shows the push-protection setting.

Each forge's owner holds these repos, and no other:

- **`web`**: public, no description, topic `frontend`, default branch `main`.
- **`api`**: no description, no topics, default branch `main`, issues on, a label `alpha`,
  merge commits allowed, and **auto-merge allowed** (`allow_auto_merge`; the live
  `request_auto_merge` case expects GitHub's "nothing to wait for" answer, not "Auto merge is not
  allowed"). Its `main` holds at the top level exactly `Cargo.toml` and `src/` (a
  `src/lib.rs`). **Private on GitLab; public on GitHub**, where a Free org enforces rulesets on
  public repos only (spec-verified-forge §7). The live `about` case expects the visibility the
  forge holds, which the run reads by a field of the forge's own when it starts.
- **`queue`**, GitHub only: public, no description, no topics, default branch `main`, with a
  ruleset that requires a merge queue on `main`. The live `owned` case lists it and the live
  `reachable` case expects it.

And `api` holds these branches and requests, made in this order:

1. **`charter/landed`**: one commit off `main` that changes `src/lib.rs` only. Its request into
   `main` is merged **with a merge commit** (GitHub's "Create a merge commit"; GitLab's merge
   method "Merge commit"), so `main`'s top level stays `Cargo.toml` and `src`.
2. **`charter/save`**: one commit off the new `main` that adds one CI job and nothing else, run
   on push only: `.github/workflows/check.yml` with `on: push` and one job that runs `true` on
   GitHub, `.gitlab-ci.yml` with one job that runs `true` on GitLab. The push runs it once and
   green: one check at the head, one pipeline. GitLab needs an instance runner for that, which
   gitlab.com grants once the account's identity is verified. Its request into `main` stays
   **open**, with the body exactly `Why this change.` + a blank line + `<!-- END charter change
   -->` and no trailing newline (`printf 'Why this change.\n\n<!-- END charter change -->'`
   into `--body-file`, or `--description` for `glab`).
3. **`charter/open`**: one commit off `main` that changes `src/lib.rs` only, with **no**
   request. The first live night opens one (`open_or_update`), and every later night updates it.
4. **`charter/red`**, GitHub only: one commit off `main` whose workflow, run on push, fails with
   exactly one `::error file=src/lib.rs,line=1::` annotation, for the `annotations` case.

After that, nothing is pushed to the fixture by hand. Besides what follows, each mutating live
case makes its own **per-run** scene (A7b, #8839) and clears it when it ends: the branches
`live/<run>/<case>/base` (at `main`) and `live/<run>/<case>/head` (one commit more, a file of
its own), and the request from the head into the base, which the case merges, comments on or
leaves open. `recently_closed` merges its request, as `merge_at` does, and then asserts that
request in the closed list: the list is one page of the requests updated last, so the fixture's
long-merged `charter/landed` request falls off it once a hundred later ones close (run
51323144086), and the request merged a moment ago never does. `enqueue_at` does it on `queue`, with the request into `main` through the merge
queue, so `queue`'s `main` grows by one merge a night; the request is left to the queue.

GitLab's per-run scene (G2, #8842) is the same branches and merge request in `api`, made through
GitLab's own API (`repository/branches`, `repository/commits`, `merge_requests`); the head's
commit is the machine user's own, under the commit email its profile sets. The machine
user is a Developer, who may make, merge into and delete any branch that no protected branch
names; on the fixture only `main` is protected, so nothing is provisioned for it.
`merge_when_ready`'s head is given one passing commit status (`POST
projects/:id/statuses/:sha` with `state=success`, the head branch as `ref` and a fixed `name`)
before its request opens. GitLab keeps it as an external pipeline that passed, at the head, on
the head branch, so it is the request's one pipeline and its head pipeline, as the case and its
recording have it. Without it, the head (cut from `main`, with no pipeline file) gets no
pipeline. purlis then waits for one, because `charter/save` ran a pipeline, unless the project
record it reads proves that none will run: Auto DevOps said to be off, and the project's
pipeline file named. The Developer is not given that proof (run 49233911744). A status runs no
job, so it needs no runner, no verified account and no compute minutes. The free tier names no
merge train, so the case ends refused, for a person to land, and nothing is merged into the
per-run base. GitHub's per-run head needs no workflow: no other request into its
per-run base ever had a check, so purlis has no sign to wait on. A protected
branch whose pattern matches `live/…` would refuse every per-run branch, and the run says so.
Deleting a source branch closes no merge request on GitLab, as it does on GitHub, so the
`finally` first closes each merge request still open from the run's head, the draft
`open_draft` opens itself among them. `keep_images` keeps its images as uploads of the project,
with no branch: two small files a night, which only a Maintainer can delete. `merge_when_ready`'s
status leaves one external pipeline record a night, which a Developer cannot delete. `enqueue_at` has
no per-run scene on GitLab: its group holds no `queue`, and a merge train is Premium.

GitLab's `update` (G3b, #8842) changes no request: its per-run scene is a milestone
`live/<run>/update` and an open issue titled `forge-live update <run>` in `api`, with no label,
milestone or assignee. The case retitles and closes that issue, sets the fixture's `alpha` label
on it and the milestone, and reads the answer back. Its `finally` closes the issue and deletes the
milestone; a Developer cannot delete an issue, so one closed issue stays a night, as `create`'s
does. The sweep deletes an active milestone titled exactly `live/<run>/<case>` and closes an
open issue titled `forge-live update …`, each older than a day. `list` and
`milestone_progress` only read: whatever `api` holds, open or changed in the first fill's 90 days,
and the open milestones on GitLab's `/-/milestones/N` pages.

On both forges the cases that merge land in `live/**` only, never in `api`'s `main`. A
`finally` closes the request
and deletes the branches, then sweeps what an earlier night left, each older than a day: refs that
start exactly `refs/heads/live/` (one stays while a request that stays names it as head or base,
or while any ref of its own run is younger), open requests from such a branch of the fixture
repo itself, and `refs/heads/purlis/browser-proof/pr-<n>` where `<n>` is a request of the
fixture repo itself from a `live/` branch, in any state. A stranger's fork request or issue is
never touched, nor a proof ref of any other request. On GitHub `keep_images` writes its proof branch
(`purlis/browser-proof/pr-<n>`) outside `live/**`, which `only-live` leaves to the token (the
operator's ruling of 2026-12-06); the case reads the ref and its tree back, and the run deletes
it. The nightly otherwise writes only three things there: it
sets the open request's body to the text above, opens or updates the `charter/open` request, and
opens an issue labelled `alpha` titled `Port the picker`. Before and after that case it closes
every open issue with that label and title, by the forge's own listing, so an issue a failed run
left open is closed by the next one. CI on the fixture runs only when
the operator pushes to it, never nightly: GitLab's `merge_when_ready` status above is a pipeline
record with no job.

Every fixture commit is made locally with the person's `noreply` address and pushed, never by
`gh pr merge` or `gh repo create --add-readme`, which commit on GitHub's side under their primary
e-mail. Every fixture workflow declares `permissions: {}` at the top; the one job that reads the
tree (`queue`'s `check`) gets `contents: read` and nothing more.

#### GitHub's `queue`

`queue`'s `main` holds a workflow `check`, run on `pull_request` and on `merge_group`, that
passes, except in a merge group whose tree holds a file `QUEUE_FAIL`: there it fails, so a
scenario can make the queue drop an entry on purpose (spec-verified-forge §4.1).

#### GitHub's rulesets, and why the token is bounded

The token can write: Contents, Pull requests and Issues read and write on `api` and `queue`.
What bounds it is the account's reach (Write on those two repos, nothing else of the org's, and
org role `member`, never owner) and these rulesets, each **active**, each with a bypass list of
**Organization admin** alone:

| Ruleset | On | Target | What it does |
|---|---|---|---|
| `protect-main` | `api` | branch `main` | requires the check `check`; the live `ruleset_protects` case reads it |
| `merge-queue` | `queue` | branch `main` | requires a merge queue and the check `check` |
| `only-live` | `api`, `queue` | every branch but `live/**/*` and `purlis/browser-proof/**` (on `queue` also not `main`, which the merge queue already closes, nor `gh-readonly-queue/**/*`, which the queue makes) | restricts creations, updates and deletions |
| `tags-locked` | `api`, `queue` | every tag | restricts creations, updates and deletions |

So the token can make, move and delete only branches under `live/` and `purlis/browser-proof/`, never
a tag, never `api`'s `main`, and nothing outside the two repos.

The `live/` and `gh-readonly-queue/` excludes end in `/**/*`, never a bare `/**`. GitHub matches
a ruleset's ref pattern with `File.fnmatch` and `FNM_PATHNAME`, where a trailing `**` is only `*`
and does not cross a `/`: `refs/heads/live/**` leaves out `live/x` but not
`live/<run>/<case>/base`, so `only-live` would refuse every per-run branch with GH013.
`live/**/*` matches at any depth, and so does `gh-readonly-queue/**/*` for the queue's `gh-readonly-queue/main/pr-<n>-<sha>`.
`purlis/browser-proof/**` is enough, because the proof branch `pr-<n>` is one level under it.

Each other permission is bounded by what it is: Merge queues read and write can queue a request
only through the checks the rulesets still require; Commit statuses and Actions are read only;
the org's Projects and Members are read only. Fine-grained tokens have no Checks permission; a
public repo's check runs are read without one.

The wizard (`work-handoff/wizard-forge-live-github.sh`) reads each ruleset back in detail
(`repos/<org>/<repo>/rulesets/<id>`, not only the list's names) before it hands over a token:
`enforcement: active`; the target; the include and exclude patterns; the rule types; and the
bypass list. It also checks that the machine account's org role is `member`: an owner is an org
admin and bypasses every ruleset.

**The nightly proves it each night, not only once.** `forge-live.yml` opens every GitHub night
with an enforcement probe (`tools/forge-live-probe.mjs`): the token pushes the branch
`probe/<run_id>` and the tag `probe-<run_id>` to `api` and to `queue`, and a rule must refuse all
four. A push that is accepted turns the night red, and the nightly's issue names the ref for the
person to delete by hand (`only-live` refuses the token's deletions too). A push refused for
another reason (an expired or unapproved token) proves nothing, and is red as well. A probe that
cannot reach GitHub is **`forge-unavailable`**: no case runs, the night claims nothing, and the
issue is left as it is, as for an unprovisioned forge.

#### Renewal every 90 days

The token expires at 90 days. `wizard-forge-live-github.sh --rotate` runs the plan check, the
ruleset and membership read-back and the `main`-only check again, then the token stage. The probe
reads GitHub's `github-authentication-token-expiration` header and, from 14 days before expiry,
writes "renew by …" in the run's summary and keeps the nightly's issue open with the same line,
even on a night that passed. An expired token turns the night red.

#### Strangers' issues and requests

`web`, `api` and `queue` are public on GitHub, so anyone with an account can open an issue or a
request on them. No live case assumes a count or an order over a repo's whole list: each selects
what the run made or what the fixture holds by a fixed name (the per-run branch prefix, the
fixture's fixed titles, an author among the machine account and the person) and compares that
set. A sweep closes only requests whose head repo is the fixture repo and whose head starts with
`live/`, so a stranger's fork is never touched. A stranger's item that breaks a case is a bug in
the case, not a flake. GitHub's interaction limit (`collaborators_only`) is a convenience the
cases never depend on.

A self-managed GitLab is FW-15's (#742): another row of the matrix with its own environment,
its host in `FORGE_LIVE_GITLAB_HOST`, which `tests/forge_contract/live.rs` already reads.

## The mixed-forge collision rule

Repos are addressed by their **bare name** — the last path segment — everywhere:
`purlis clone api`, `purlis status`, `docs/topology.md`. That's convenient until two
different forges (or two blocks of the *same* forge kind — e.g. two GitHub orgs, or a
GitLab group whose subgroups both have a repo called the same thing) expose a repo with
the same bare name. `purlis discover` refuses to guess which one you meant:

- **Different forges, same bare name** (`gitlab:api` and `github:api`) — qualify it:
  `purlis clone github:api`. The `<forge>:<name>` prefix disambiguates.
- **Same forge, different namespace, same bare name** (e.g.
  `acme/team-a/api` and `acme/team-b/api` under one GitLab group with subgroups, or two
  `[[forge]]` blocks of the same kind) — there is **no forge-qualifier that can tell
  these apart**, since they're already on the same forge. The only fix is excluding one
  of them via that block's `exclude = [...]` in `charter.toml`.

Either way, `purlis discover` names both colliding repos (their full
`path_with_namespace`, not just the ambiguous bare name) and stops rather than picking
one silently — a workspace clone's on-disk path is derived from the bare name, so
guessing wrong would mean two unrelated repos could clone over each other.

See `docs/control-plane.md` for the full `charter.toml` reference, including a worked
mixed-forge example.

## Project readiness (one login, slice D)

`forge::readiness` answers, per project, whether the forge would let *everyone else* with access
sign in to purlis and work. It is not part of `ForgeBackend`: its forge-specific reads are a
separate trait, `readiness::Probe`, implemented in `github/readiness.rs` and `gitlab/readiness.rs`
(so no request is built outside those two), and the default branch's protection is read through
the seam's own `Requests::ruleset_protects`. The merge hold reads the lock instead
(`lock::covers_branch`, G6b), which needs the bypass lists only a repo's admins are shown.
Nothing is stored (a report is derived on each ask), so there is no tier to name.

| Check | GitHub | GitLab | Applies to |
|---|---|---|---|
| Role | `GET repos/{o}/{r}`: `permissions` (`admin`, `push`, `pull`) | `GET projects/{path}`: `permissions.project_access` and `group_access` levels (Developer 30 pushes, Maintainer 40 administers) | every connection |
| Organization approval | the same read: a **403** naming "OAuth App access restrictions" is blocked; a private organization repo that reads is approved; a public one proves nothing, so unknown. A 403 with `X-GitHub-SSO` is SAML (unknown, with its own way out); a rate limit says nothing (unknown); any other 403 names no cause, so it is unknown and guided with both the OAuth restriction and the IP allow list | none (GitLab has no approval of an OAuth app) | GitHub organization repo; **ready only over purlis's own sign-in**, unknown over the CLI login or an imported one |
| purlis on the server | purlis ships no registration for the host and the person pinned none (`registered::pinned`; unreadable pins are unknown; anything but github.com unless pinned): blocked, the server's admin, or the organization's owner, registers an OAuth app with the device flow on | the same (anything but gitlab.com; a group's owner registers it for the group) | sign-in or CLI |
| Server allows OAuth applications | none | `GET application/settings`: `user_oauth_applications` (administrators only; anyone else is unknown) | GitLab, self-hosted, sign-in or CLI |
| Merges into the default branch gated by a rule (points at the lock row, #9480) | `ruleset_protects` | `ruleset_protects` | every connection |
| CI token may push | `GET repos/{o}/{r}/actions/permissions/workflow` (admins only; else unknown) | `ci_push_repository_for_job_token_allowed` on the project | token (`CI` set) |

A check is **ready**, **blocked** (with who can fix it: you, owner, admin) or **unknown**, and an
unknown is never ready: a report is ready for all users only when every check that applies is.
`purlis doctor` shows the `project readiness` row (not in the preflight, which asks no network),
and the app's Settings › You › Ready for all users shows the same checks with their steps and
request texts.

**The connection is the real one.** The window carries the `Connection` its call takes
(`signin::connection`): `SignIn` only for purlis's own OAuth sign-in, `Cli` for the `gh` or `glab`
login (what `purlis doctor` reads over, and the window where the person has not signed in to
purlis on the host), `Token` in CI. A private organization repo that reads over the CLI login says
nothing about purlis's approval, so that check is unknown there, with a step to sign in to purlis.

**What cannot be detected is guided, never judged** (ADR D10): Enterprise Managed Users, outside
collaborators where approval requests are off, IP allow lists and SAML. A plain 403 gives a row
that names both the OAuth restriction and the allow list; a SAML 403 (`X-GitHub-SSO`) gives its own
steps. None is ready. No address from a response header is copied into a link or a request text.

**Where it runs.** The check reads the person's own forge login, so it is the window's alone
(`plane_readiness` is in `WINDOW_ONLY`: no link, so no chat, can call it) and `purlis doctor`
refuses it inside a chat ("run it from the window"). A doctor that checked nothing (no plane, no
repository, no origin) says "not checked", never green. The Settings group asks when it is opened
(the person opened it; the read is window-only and read-only) and again each time they press Check
again; nothing is kept.
