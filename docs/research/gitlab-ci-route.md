# GitLab's CI route: which settings close it, and who can read them

Research, 2026-12-09, part of #7214 (G10). Repo facts are read from `origin/main` at
`07b671c755`. The question comes from the forge-credential lock design
(`docs/research/forge-credential-lock.md` at `413b8ac0e7`, not on main), sections 3 and 6.4, which
marks it **[verify]** and was written before ADR 0128. Its Developer-token slices are superseded
and not used here.

**How this was read, and what was not.** The chat that wrote this could not open GitLab's
documentation: its request to `docs.gitlab.com` was refused by the chat's command classifier before
it reached the network. The pages it tried were:

- `docs.gitlab.com/ci/variables/` (protected variables, group and instance variables)
- `docs.gitlab.com/ci/runners/configure_runners/` (protected runners)
- `docs.gitlab.com/ci/environments/protected_environments/`
- `docs.gitlab.com/ci/jobs/ci_job_token/` (the job token and its allowlist)
- `docs.gitlab.com/ci/variables/run_pipelines_with_variables/` (who may set pipeline variables)

**Every GitLab fact below is therefore from memory and marked [verify]**: the API paths, the field
names, the least role that reads each one and the tiers. ADR 0128 and its amendments are read from
the repo and are not marked. Nothing was run against a live GitLab. The probe in Appendix A is
how the person settles the [verify] marks against the fixture.

## 1. The route, restated under ADR 0128

Under ADR 0128 a chat holds no token. Its proxy **acts as the person**, inside the chat's recorded
repos (D7). On GitLab that changes the shape of the route the lock design describes:

- **A pipeline on a chat's branch runs as the person.** The person's user is the one who pushed
  (D3a), so the pipeline's triggering user, its job token and every "who" check GitLab makes
  (protected environment deploy access, approvals by the triggering user) are the person's
  [verify]. **A setting that decides by *who* cannot tell the chat from the person.** Only
  settings that decide by **which ref** separate them, and only as far as the proxy keeps a chat
  off the refs those settings protect. On a branch create the proxy checks only its own list
  (D3f, `repo.protects`): the default branch, purlis's built-in names and prefixes, and the
  project's committed `[risk] protected_branches`. The forge read carries no branch-protection
  rules (`app/src-tauri/src/forgeroute/prod.rs`), so a GitLab protected-branch pattern outside
  that list is **not known to the proxy** (#9296). It pushes no tag.
- **The chat cannot edit the pipeline file without a press.** The lock design said the chat
  "can edit the file itself with Developer". Since D8.3, a push that adds, changes or deletes any
  `.yml` or `.yaml`, `.gitlab-ci.yml` or the project's `ci_config_path` is held for the person.
  What stays open is **what the existing pipeline runs**: a script, a `Makefile` or a test file
  the chat edits on its own branch (D3h.6). That is the route this note is about.
- **Push options are refused by the proxy** (D3e), and its GitLab route has no pipeline-create
  call, only a retry with an empty body (amendment of 2026-11-22). So the chat itself cannot set
  pipeline variables through the proxy, whatever the project allows. The project setting still
  matters for every other way a pipeline is started (row 7).

What reaches code the chat wrote, on an unprotected branch, is then:

1. **CI/CD variables that are not protected**, at the project, every ancestor group and the
   instance [verify].
2. **Runners that take jobs from unprotected refs**, and whatever their hosts hold between jobs
   [verify].
3. **The job token**, issued to the job as the person, with its own short list of endpoints and
   the other projects that let this one in [verify].
4. **Environment-scoped variables** of an environment whose deploy jobs the existing pipeline runs
   on any branch, where the environment is not protected [verify].

**Masking is not a closure.** A masked variable is hidden in the job log only [verify]. Code in
the job reads its value, so a masked unprotected variable is open [verify: the "hidden" variant of
17.x changes only who can see the value in the UI and API].

## 2. The table

States: **closed** (the setting, as read, keeps that class of thing away from a chat's branch);
**open** (it does not); **cannot read** (the person's sign-in cannot read it, so purlis does not
know). **Cannot read is never shown as closed.** Rows whose tier may be paid say
`UNVERIFIED_TIER` until a probe on a Free project shows otherwise.

| # | Setting | API call and field that shows it [verify all] | Least role that reads it [verify] | Tier [verify] | State it gives [verify] |
|---|---|---|---|---|---|
| 1 | **CI/CD on for the project** | `GET /projects/:id` → `builds_access_level` (`disabled`, `private`, `enabled`) | Reporter (field present on the project read) | Free | `disabled`: the **whole route is closed**, skip every other row. Otherwise open, read on. Field absent: cannot read |
| 2 | **Project variables protected** | `GET /projects/:id/variables` → per variable `protected`, `masked`, `environment_scope` (never read `value`) | Maintainer | Free | Every variable `protected: true`, or none: closed. Any `protected: false`: **open**, listed by key only. 403: cannot read |
| 3 | **Group variables protected**, each ancestor group | `GET /groups/:id/variables` → `protected`, `masked`, `environment_scope` | Owner of that group (Maintainer on some versions) | Free | As row 2, per group. **One group that cannot be read makes the row "cannot read"** |
| 4 | **Instance variables protected** (self-hosted) | `GET /admin/ci/variables` → `protected` | Administrator | Free | gitlab.com: none a customer sets, closed. Self-hosted, person not admin: **cannot read** |
| 5 | **Project and group runners protected** | `GET /projects/:id/runners` (ids, `runner_type`, `status`), then `GET /runners/:id` → `access_level` (`ref_protected` or `not_protected`), `run_untagged`, `locked` | Maintainer of the project (owner of the group for a group runner's details) | Free | Every online project or group runner `ref_protected`: closed. Any `not_protected`: **open** (its host is shared with whatever else it runs). A runner whose details are refused: cannot read |
| 6 | **Instance runners** | `GET /projects/:id` → `shared_runners_enabled`; their details need `GET /runners/:id` | Reporter for the switch; **Administrator** for an instance runner's details | Free | `false`: closed. `true` on gitlab.com: GitLab-hosted runners, a new machine per job, so the **host** row is closed [verify], and the variables they get are rows 2 to 4. `true` on self-hosted, person not admin: **cannot read** |
| 7 | **Who may set pipeline variables** | `GET /projects/:id` → `ci_pipeline_variables_minimum_override_role` (`no_one_allowed`, `developer`, `maintainer`, `owner`); older instances: `restrict_user_defined_variables` | Maintainer (setting fields are left out of the project read for lower roles) | Free | `no_one_allowed`, or a role above the person's: closed. Otherwise open **outside the proxy** (the proxy refuses push options and has no pipeline-create route, section 1). Absent: cannot read |
| 8 | **Job token may push to this repository** | `GET /projects/:id` → `ci_push_repository_for_job_token_allowed` | Maintainer | Free | `false`: closed. `true`: **open** (a job on a chat's branch pushes as the person, past the proxy's ref rules, as far as the person's own protected-branch rights allow). Absent: cannot read |
| 9 | **Who this project's job token can reach** | Each **other** project's inbound allowlist: `GET /projects/:other/job_token_scope` → `inbound_enabled`, then `.../job_token_scope/allowlist` and `.../groups_allowlist` | Maintainer of **each other project** | Free | **Cannot read** in general: it is a setting of every project the person can reach, not of this one. Closed only for a named project the person maintains whose allowlist leaves this project out |
| 10 | **Who can reach this project with their job token** | `GET /projects/:id/job_token_scope` → `inbound_enabled`; `.../allowlist`, `.../groups_allowlist`; fine-grained `job_token_policies` per entry (18.x) | Maintainer | Free; fine-grained permissions `UNVERIFIED_TIER` | Not the chat's route, the reverse one: other pipelines reaching this repo. `inbound_enabled: true` with a short list: closed for outsiders. `false`: open. Shown for completeness; G11 may drop it |
| 11 | **The job token's own reach in its project** | None: the endpoint list is fixed by GitLab (releases, packages, registry, deployments, some job reads [verify]) | — | Free | **Open, and no project setting closes it** except row 1 and row 8. A release or tag the job token creates is checked against the **person's** protected-tag rights, so the CI route reaches D8.2's class of act as the person [verify]. Named as a residual (section 4) |
| 12 | **Protected environments** | `GET /projects/:id/protected_environments` → `deploy_access_levels`, `required_approval_count`, `approval_rules`; group level: `GET /groups/:id/protected_environments` | Maintainer (Owner at group level) | `UNVERIFIED_TIER` (Premium) | Deploy access decides by **who**, so it does not separate the chat from the person. **Closed for that environment's scoped variables only where approvals are required** and the proxy refuses the approval call (D3e refuses approvals as the person). No protected environments: **open** for environment-scoped variables. 403, or a Free project: cannot read |
| 13 | **Protected branch and tag patterns** | `GET /projects/:id/protected_branches` → `name`, `push_access_levels`, `merge_access_levels`; `GET /projects/:id/protected_tags` → `name`, `create_access_levels` | Developer for branches (`tools/land.mjs` reads them through the proxy, amendment of 2026-11-22); Maintainer for tags | Free (roles); groups and users in a rule `UNVERIFIED_TIER` | Not a closure on its own: it says **which refs** rows 2 to 5 protect. **Closed for the default branch, purlis's built-in names and the project's committed list** (`[risk] protected_branches`), which the proxy refuses a chat's new branch on (D3f). A forge pattern outside those is not known to the proxy (#9296), so G11 must compare the two and show a difference as **open**. Tags: protected variables reach only protected refs [verify]. **A protected tag pattern the person may create tags under** makes a tag the job token creates as the person (row 11) a protected ref, which gets the protected variables and protected runners [verify]. No protected tag pattern: a tag is unprotected and gets only what an unprotected branch gets |
| 14 | **The runner host's own credentials** | None: files, cloud roles and sockets on a self-managed runner's machine are not in any API | — | — | **Cannot read**, always. Closed only by row 5 (no unprotected runner shares that host) |

**Who reads.** Under ADR 0128 the reader is **the app, with the person's sign-in**, on the person's
press or at the readiness check (D10.1), never a chat and never a chat's token. The proxy does not
carry `variables` (amendment of 2026-11-22, item 3), and nothing here adds a chat route. A person
below **Maintainer** gets "cannot read" on rows 2, 3, 5, 7, 8, 10, 12 and 13's protected tags
[verify]. That is the usual case for a contributor, and the readiness view says so: *"Only a
Maintainer can see whether this project's CI keeps its secrets from your branches."*

## 3. What G11 should read, in order

G11 is the GitLab side of the readiness check (D10). It reads, as the person:

1. **`GET /projects/:id`** (1 call; already made for D8.3's `ci_config_path`). It gives row 1, and
   rows 6, 7 and 8. It also gives the person's access level (`permissions`), the ancestor groups
   (`namespace.full_path`) and the tier where the host reports it. **CI off ends the read.** **Below
   Maintainer, mark rows 2, 3, 5, 7, 8, 10, 12 and 13's protected tags "cannot read" without
   calling them**, the same list as section 2. The status is still the forge's: the probe's
   Developer column says whether that shortcut matches what GitLab answers.
2. **`GET /projects/:id/variables`** (1 call, more if paginated): row 2, keys and flags only.
3. **`GET /projects/:id/runners`**, then **`GET /runners/:id`** for each non-instance runner (1 + r):
   row 5.
4. **`GET /groups/:id/variables`** for each ancestor group (g): row 3. Stop at the first 403 and
   mark the row "cannot read".
5. **`GET /projects/:id/protected_environments`** (1): row 12. A 403 or 404 on a Free project is
   "cannot read", not "none".
6. **`GET /projects/:id/protected_branches`** (1, Developer [verify]) and, for a Maintainer only,
   **`/protected_tags`** (1): row 13. The branch patterns are compared with the proxy's own list
   (row 13); a pattern the proxy does not know is shown as open.
7. **`GET /projects/:id/job_token_scope`** (1, Maintainer): row 10, only if the person wants the
   reverse direction shown.

Rows 4, 9, 11 and 14 are **not called**. They are stated: 4 and 14 as "cannot read" (row 4 on
self-hosted only), 9 as "cannot read", and 11 as the residual.

**Cost per repo:** Maintainer, CI on: **6 + r + g** calls (7 + r + g with row 10), plus pages.
With r = 2 runners and g = 2 groups, that is 10. Below Maintainer: **2** calls (the project and
its protected branches), never `protected_tags`. CI off: **1**. Rows 3 and 12 at group level
repeat per group and can be cached per group for the check's run. They are never cached across
runs, because a setting the person changes must show on **Check again** (D10.3).

**What the readiness view says.** The overall state is **open** if any row is open. It is **cannot
read** if no row is open and any row cannot be read. It is **closed** only when every called row
is closed and the residual of row 11 is stated. Following D3h.6, this is **advice, never a
condition**: an open route does not stop a chat from pushing. It names the owner's step: protect
variables, protect runners, set pipeline variables to no one, turn off the job token's push.

## 4. Residuals, named

- **Row 11, the job token as the person.** Every pipeline on a chat's branch gets a job token with
  the person's identity and GitLab's fixed endpoint list. No project setting narrows that list
  within the project [verify]. What it can reach is bounded by the person's own rights, including
  protected tags [verify]. A project whose people have tag-creating rights should protect its tag
  patterns for a role above the people who use purlis, or accept this. The same residual holds
  more than the repository [verify each against the probe, #9436]:
  - **Project Secure Files**: any job downloads them with its job token, and they have no
    protected flag.
  - **Terraform state** kept by GitLab: a job token reads and writes it.
  - **The container and package registries**: a job token pushes to them.
  - **OIDC `id_tokens`**: a job on any branch mints one. A cloud trust policy that does not pin
    `ref_protected` (or the ref) hands its cloud credentials to a chat's branch.
  - **A release, and the tag it makes**: a release on a tag that does not exist creates the tag
    as the job's user, under the person's protected-tag rights.

  None of these moves the lock's state today: they are named in `Residual::CiJobTokenActsAsPerson`.
- **Row 9, other projects.** What this project's job token reaches elsewhere is set by the other
  projects, which the person may not maintain.
- **Row 14, a runner's host.** Nothing in the API says what a self-managed runner's machine holds.
- **Unprotected variables a person decides are not secret.** purlis cannot tell a secret from a
  setting by its key. It lists the keys and lets the person judge. Whether a person can mark a key
  as "not a secret" is a G11 decision, not this note's.

## 5. What the lock reads, as built (2026-12-14)

The lock row reads the route into the same lock as the protected rules
(`crates/purlis-core/src/forge/gitlab/lock.rs`, `forge/lock.rs`'s `CiRoute`), not into a
readiness view of its own:

- **Row 1**: `builds_access_level` from the project read already made. `disabled` closes the
  route and nothing else of it is read; `enabled` and `private` (pipelines seen by members only)
  are on. An answer without the field, or with a word not among these three, cannot be read.
- **Row 2**: each project variable that is not protected is a gap, named by key and environment
  scope. A refused list makes the whole lock cannot read, as the protected tags already do (both
  are a Maintainer's). A list that is not JSON says so without quoting any of it: the answer holds
  values, and the words are cached and shown. A refused list says its status alone, for the same
  reason. **Nothing of the list is stored**: the native transport's ETag store, which is on disk,
  keeps neither its body nor its tag, and the project record, which may hold `runners_token`, is
  not kept either. A variable whose answer has no `protected` cannot be read.
- **Row 3**: a project whose namespace is a group (`namespace.kind`) gets its groups' variables,
  which are not read: one gap names the group as unread, never as closed. A user's project has
  none. A namespace kind purlis does not know cannot be read.
- **Row 5**: each project or group runner that is `not_protected` is a gap; one whose details are
  refused or not found is a gap too ("unread"), never protected, and one whose details fail
  otherwise (a 5xx) makes the lock cannot read. A refused runners list, a runner type purlis does
  not know, or an access level it does not know cannot be read. Instance runners are not read.
- **Row 8**: `ci_push_repository_for_job_token_allowed` from the project read. `true` is a gap
  (a job on a chat's branch pushes as the person); an answer without it cannot be read, and says
  that the GitLab may be too old to have the setting.
- **Row 13, as far as it touches the route**: "protected" closes a variable or a runner only
  while a chat cannot make a protected ref. Each protected branch rule a branch other than the
  ones the lock covers can match (a wildcard, or another branch's name) is a gap while CI/CD is
  on: a branch a chat makes under it is protected, so its pipelines, a merge request's from it
  included, get the protected variables and runners. The proxy does not know the forge's
  patterns (#9296), so the difference is shown as open. The tag route is said with row 11: a tag
  the job token makes under a protected tag rule the person may create under is protected too.
- **Rows 4 and 6** are one stated residual (the instance's variables and runners), and **row
  11** another (the job token acts as the person; within the project only turning CI/CD off
  closes it and only row 8 narrows it). **Rows 7, 10 and 12 are not read yet**: who may set
  pipeline variables, who may reach this project with their job token, and protected
  environments.
- **Push rules and code-owner approval** (Premium) are not read, and need not be for the lock:
  each only adds a restriction to a push or a merge, so neither can open a way the rules read
  here close.
- A project whose rules name roles only (no user, no group: GitLab Free) says so as a residual.
  A rule naming a deploy key still names roles only in this sense.
- Every list (protected rules, variables, runners) ends where `x-next-page` says (#9436): empty
  on the last page, else the next page's number, which must be the next one. A short page never
  ends a list, since a host may serve fewer than the 100 asked. Where the header is not there (a
  transport that keeps none), an empty page ends the list and a short one does not; a full page
  that does not say whether another follows cannot be read, and neither can a page whose header
  contradicts it. A list still not ended after three pages cannot be read, and says so.
- GitHub's reader does not read its CI route; its lock says so as a residual.

The chat that built this could not open `docs.gitlab.com` either (refused before the network),
so the shapes are still from memory. Every GitLab recording is hand-written; the probe below,
run by the person (#9436), is what turns them into live recordings.

### 5.1 Three shapes read so that no answer of them reads locked on a guess (#9436)

Three assumptions of the protected rules' read decide a lock state and are not yet seen against a
live GitLab. Until the probe settles them, each is read the way that fails closed, and every
GitLab lock recording names the doc shape class it stands for (its `shape`, one of
`GITLAB_SHAPES` in `tests/it/forge_contract/lock.rs`), so the probe confirms or refutes a class
at once:

- **Group protected branches** (Premium). Whether `GET /projects/:id/protected_branches` lists the
  rules a group sets is not known, nor which rule wins where both name a branch, so a group rule
  could let others push where the project's rules do not. A project in a group names its group's
  protected branch rules as unread, a gap the person may accept, with CI/CD off as well as on.
  The group's own list is not read: it would rest on more unconfirmed shapes (its tier, whether a
  group below the top one has one, which rule wins) and on a role in the group the person often
  does not hold, as row 3's variables do. The push check and the CI-file hold do read every
  ancestor group's list (#10084, #10188), and they fail closed where one is unread. GitLab keeps
  group protected branches on top-level groups only, and their list needs a high role in the
  group to read. So for most subgroup projects, and for sign-ins below that role, a new branch
  name stays refused and no branch vouches for the pipeline file. That is still to be confirmed
  against the live fixture (#8842).
- **A wildcard over nested names.** GitLab documents its `*` as running past a `/`. The lock
  claims only what holds whichever way it reads: a `*` within one `/`-separated part
  (`release/*` covers `release/next`). A branch only a `*` past a `/` would name
  (`release/v1/next`) reads as not covered. A tag rule `*` names every tag, and any other tag
  rule names only some, which covers none of what the lock reads. A rule wider than the lock
  (row 13) is still any wildcard, since there the wider reading is the one that fails closed.
- **Paging.** As the list item above: by `x-next-page`, never by a short page.

What the probe should record to settle each: row 13a on a project whose group has a protected
branch rule of its own; a rule `release/*` and a branch `release/v1/next` (does
`GET /projects/:id/repository/branches/release%2Fv1%2Fnext` answer `protected: true`?), and a
tag `a/b` under the tag rule `*`; and row 13a with `per_page=1` on a project with two rules,
keeping the response headers (`curl -D`).

One more read is trusted, not read the way that fails closed, and is on the same list for the
live fixture (#8842, #10222): **an existing branch's own `protected: false`** where a group's
rule list is unread. The push check then lets a push to that branch through on the branch's own
flag (`open_unless_flagged` in `forge/gitlab/mod.rs`). That holds only if GitLab works the flag
out from the group's protected branch rules as well as the project's, on every version purlis
meets. To settle it, the probe records `GET /projects/:id/repository/branches/<branch>` for a
branch that only a top-level group's rule covers, with no project rule naming it, on gitlab.com
and on a self-managed instance, read by a sign-in that can't list the group's rules. Each should
answer `protected: true`. Until then the trust stays, and a `false` there is the case to watch.

## Appendix A. Read-only probe

The person runs it, **twice**: once with the fixture's owner token, once with its Developer user's
token. It makes **GET requests only** and writes `answers.tsv` (row, HTTP status, a filtered
summary). **It never writes a variable's value**: each answer goes through `jq` straight into a
list of named fields, and the raw body is deleted. The token is handed to `curl` in a config file
in a private temporary folder, never on its command line. Needs `curl` and `jq`; runs on macOS's
bash 3.2.

```bash
#!/usr/bin/env bash
# gitlab-ci-route-probe.sh: read-only. Run by the person, never by a chat.
# API=https://<host>/api/v4  TOKEN=<token>  PROJECT=<url-encoded path or id>
# AS=owner|developer  OUT=answers-$AS.tsv
set -euo pipefail
: "${API:?}" "${TOKEN:?}" "${PROJECT:?}" "${AS:?}"
OUT="${OUT:-answers-$AS.tsv}"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
# The token goes to curl through a config file (printf is a builtin), not its argv.
( umask 077; printf 'header = "PRIVATE-TOKEN: %s"\n' "$TOKEN" > "$TMP/auth" )
printf 'as\trow\tpath\tstatus\tsummary\n' > "$OUT"

get() { # get <row> <path> <jq filter>
  local row="$1" path="$2" filter="$3" code summary
  : > "$TMP/body"
  code="$(curl -sS -K "$TMP/auth" -o "$TMP/body" -w '%{http_code}' "$API$path")" || code="${code:-000}"
  if [ "$code" = 200 ]; then
    summary="$(jq -c "$filter" < "$TMP/body" 2>/dev/null || echo 'unparsed')"
  else
    summary="$( (jq -c '.message // .error // empty' < "$TMP/body" 2>/dev/null || true) | head -c 200)"
  fi
  rm -f "$TMP/body"
  printf '%s\t%s\t%s\t%s\t%s\n' "$AS" "$row" "$path" "$code" "$summary" >> "$OUT"
}

P="/projects/$PROJECT"
get v  "/version" '{version, revision, enterprise}'
get 1  "$P" '{builds_access_level, shared_runners_enabled, group_runners_enabled,
  ci_pipeline_variables_minimum_override_role, restrict_user_defined_variables,
  ci_push_repository_for_job_token_allowed, ci_config_path,
  namespace: .namespace.full_path, access: .permissions}'
get 2  "$P/variables?per_page=100" '[.[] | {key, protected, masked, hidden, environment_scope}]'
get 5a "$P/runners?per_page=100" '[.[] | {id, runner_type, status, is_shared}]'
get 12 "$P/protected_environments" '[.[] | {name, deploy_access_levels, required_approval_count}]'
get 13a "$P/protected_branches" '[.[] | {name, push_access_levels, merge_access_levels}]'
get 13b "$P/protected_tags" '[.[] | {name, create_access_levels}]'
get 10 "$P/job_token_scope" '{inbound_enabled, outbound_enabled}'
get 10b "$P/job_token_scope/allowlist" '[.[] | .path_with_namespace]'
get 4  "/admin/ci/variables" '[.[] | {key, protected, masked}]'

# Row 5b: each runner the project lists, by id.
# If row 1 or 5a was not a 200, their summary is a message, and these lists come out empty.
for id in $(awk -F'\t' '$2 == "5a" { print $5 }' "$OUT" | jq -r '.[]?.id' 2>/dev/null || true); do
  get 5b "/runners/$id" '{id, runner_type, access_level, run_untagged, locked, tag_list}'
done
# Row 3: each ancestor group, from the namespace row 1 returned.
NS="$(awk -F'\t' '$2 == "1" { print $5 }' "$OUT" | jq -r '.namespace? // empty' 2>/dev/null || true)"
G=""
parts=()
[ -n "$NS" ] && IFS='/' read -r -a parts <<< "$NS"
# bash 3.2 under set -u calls an empty "${parts[@]}" unbound; the +-form expands to nothing.
for part in ${parts[@]+"${parts[@]}"}; do
  G="${G:+$G%2F}$part"
  get 3 "/groups/$G/variables?per_page=100" '[.[] | {key, protected, masked, environment_scope}]'
  get 12g "/groups/$G/protected_environments" '[.[] | {name, deploy_access_levels}]'
done
echo "wrote $OUT"
```

On a user namespace (no group), row 3's calls answer 404. That is expected, and it is recorded.

## Appendix B. Answers, to fill from the fixture

Filled by the person from `answers-owner.tsv` and `answers-developer.tsv`. Left empty here: this
chat could not reach the fixture, and does not guess its answers.

| Row | Call | Owner: status | Owner: what it showed | Developer: status | Developer: what it showed | [verify] settled? |
|---|---|---|---|---|---|---|
| v | `GET /version` | | | | | |
| 1 | `GET /projects/:id` | | | | | |
| 2 | `GET /projects/:id/variables` | | | | | |
| 3 | `GET /groups/:id/variables` (each) | | | | | |
| 4 | `GET /admin/ci/variables` | | | | | |
| 5a | `GET /projects/:id/runners` | | | | | |
| 5b | `GET /runners/:id` (each) | | | | | |
| 10 | `GET /projects/:id/job_token_scope` | | | | | |
| 10b | `GET /projects/:id/job_token_scope/allowlist` | | | | | |
| 12 | `GET /projects/:id/protected_environments` | | | | | |
| 12g | `GET /groups/:id/protected_environments` (each) | | | | | |
| 13a | `GET /projects/:id/protected_branches` | | | | | |
| 13b | `GET /projects/:id/protected_tags` | | | | | |

Also record the fixture's **GitLab version and tier** (`GET /version` as the owner, and the plan
shown on the group's or namespace's billing page; the probe's row `v` gives the version). Several
fields above appeared in a particular release, and a field missing on an older instance is
"cannot read", not "closed".
