# Amendment 2026-12-04: held CI starts, deployments on the floor, and retired `gh` intents

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8 (held acts);
the amendment of 2026-11-22, "the route carries GitLab CI and land reads", which refuses GitLab's
`play` as `Refusal::Approval`; the amendment of 2026-11-27, "forge operations under policy", §6
(the fixed forge floor), §10 (refusal text) and its Phasing line "deployments: a deployment's and
its status's creation, or a floor entry"; and the amendment of 2026-12-01, "the route carries a
workflow dispatch on a chat's own branch" (#8381). It records the person's four rulings of 2026-12-04 on the forge
questions left open by #7784, #7777, #7808 and the `purlis forge` epic (#8825). Docs only.

## What was open

- **`workflow_dispatch`.** #7784 planned a permit path: a permit naming a workflow file and an
  allowlist of inputs, on the default branch. The 2026-12-01 amendment had since carried a listed
  workflow on the chat's own branch, and refused every other dispatch. Which of the two stands,
  and what an unlisted dispatch gets, was not decided.
- **GitLab's job `play` and pipeline create.** §6 put both on the floor: `play` under "approving
  a CI run or a deployment", `POST pipeline` with variables beside the pipeline schedules. The
  `purlis forge ci` outline (#8847, #8825 §8) held them for the person's Allow instead.
- **Deployments.** M81 (#7808) left a deployment and its status either permit-required actions or
  a floor entry.
- **Retiring a `gh` intent.** #8825 refuses a covered `gh` command once `purlis forge` carries its
  intent, but §10 had no kind of refusal for it, and reads have no Cedar action to refuse.

## Decision

The person's rulings of 2026-12-04.

### 1. `workflow_dispatch`: the 2026-12-01 rule stands, everything else is held

- **Unheld:** a workflow on the project's `[workflow_dispatch]` list, on a branch the chat owns,
  exactly as the 2026-12-01 amendment decides it. Nothing in that rule changes.
- **Held:** a dispatch of any other workflow, or on any other ref, is a held act. The Ask shows
  the workflow file, the ref and every input, and the person presses Allow each time. No answer
  stands: the next such dispatch asks again.
- **#7784's permit path is dropped.** No permit, template or mode makes a dispatch outside the
  list unheld. `ci.dispatch` stays in the class of new abilities (§5) for its unheld row; the held
  row is decided by no policy, as a fork is (§2's "held, no action").

The 2026-12-01 refusals `NotListed`, `DefaultBranch`, `Protected` and `NotOwned` become the held
act. Malformed and non-branch dispatch targets stay refused, not held: a numeric workflow id
(`ById`), a workflow name with a `/`, an encoded `/` (`%2F`, or `%252F` once decoded), a `\` or a
`..`, no `ref`, a ref that is not a branch (a tag, any other `refs/…`, a commit SHA), a fork's
branch, a body key outside `ref` and `inputs`, and a query. This is the steward's reading,
accepted on 2026-12-04, and stricter than the ruling's words: the person ruled on dispatches of
another workflow or ref, and a malformed request is not one to ask about. A held dispatch is
still sent as `refs/heads/<branch>`.

### 2. GitLab job `play` and pipeline create are held acts

They leave the floor (§6) and join the held acts (D8). The Ask shows the job, or the pipeline's
ref, and **every variable and every input** with its value, and the person presses Allow each time. No answer
stands, and no policy makes either unheld.

- **`play`:** `POST projects/{id}/jobs/{job_id}/play`, with its `job_variables_attributes`. This
  amends the 2026-11-22 amendment, "the route carries GitLab CI and land reads", which refused it
  as `Refusal::Approval`.
- **Pipeline create:** `POST projects/{id}/pipeline`, held whether or not it carries `variables`
  or `inputs`: a chat starting a pipeline is the act the person presses for. This answers the 2026-12-01 amendment's `DispatchRef::GitLab`, "a separate question", for this
  route.
- **Still on the floor:** pipeline schedules, and the pipeline triggers (`trigger/pipeline`,
  `ref/{ref}/trigger/pipeline`), which carry a trigger token. A job's retry and every cancel stay
  as the 2026-11-22 amendment leaves them.

### 3. A covered `gh` intent is retired by a refusal in code

Once `purlis forge` covers an intent at parity (#8825, §8 and §9), the route refuses that intent
when it arrives by `gh` (or `glab`) and not by `purlis forge`:

- **One refusal per intent, in code.** It is keyed on `context.via`, which the host supplies and
  which says how the request reached the route: through a forge CLI, or from `purlis forge`. It is
  **not a Cedar rule**: reads have no action (§1), so Cedar could not refuse a read, and the
  retirement is purlis's own, not a policy author's to loosen.
- **The teaching message names the `purlis forge` command** that does the same thing, written out
  for the request it refused (§10).
- **The verdict-parity test** (#8825, §8) compares the verdicts of `gh` and `purlis forge` for
  each operation, and expects **the same verdict until an intent is retired**. After that, the
  `gh` side expects the retirement refusal and the `purlis forge` side keeps the verdict.

### 4. Deployments are on the fixed forge floor, reads and writes

The person ruled: "Floor: never: chats can't read OR write deployments". A deployment and its
status have no action and never will (#7808). Reading them joins the floor (§6) beside writing
them:

- **GitHub:** `repos/{o}/{r}/deployments` and everything under it (`deployments/{id}`,
  `deployments/{id}/statuses`, `deployments/{id}/statuses/{status_id}`), and an environment's
  deployment views (`environments/{name}/deployment-branch-policies` and
  `environments/{name}/deployment_protection_rules`, and their `apps`), with any method.
- **GitLab:** `projects/{id}/deployments` and everything under it (`deployments/{deployment_id}`,
  its `merge_requests` and `approval`), with any method.
- **GraphQL, on either forge:** a deployment field read and a deployment mutation, as the REST
  routes are: GitHub's `deployments` and `latestDeployment` connections, a `Deployment` or
  `DeploymentStatus` reached by `node` or `nodes`, and the `createDeployment`,
  `createDeploymentStatus` and `deleteDeployment` mutations; GitLab's `deployment` and
  `deployments` fields and its deployment mutations. A document that names one, in a query or a
  mutation, with its aliases and fragments resolved, is refused whole.

GitHub's deployment reads are already refused today, as `NotOnList` ("not on the list": no row
maps them, verdict census #8854). The floor makes that permanent: it is a fixed refusal that no
permit, template or mode can lift, where `NotOnList` would give way to a row added later.

## §6 as amended

The floor's list changes in four lines:

- "approving a CI run or a deployment: `actions/runs/{id}/approve`, `pending_deployments`,
  `deployment_protection_rule`, and GitLab's `play`" now reads "approving a CI run or a
  deployment: `actions/runs/{id}/approve`, `pending_deployments` and
  `deployment_protection_rule`". GitLab's `play` is a held act (ruling 2).
- "pipeline schedules (`pipeline_schedules`), and GitLab's `POST pipeline` with variables" now
  reads "pipeline schedules (`pipeline_schedules`)". GitLab's pipeline create is a held act
  (ruling 2).
- "`repository_dispatch`, and GitLab's pipeline triggers, which carry a payload of the caller's
  choosing" stays, and now names the trigger routes: `trigger/pipeline` and
  `ref/{ref}/trigger/pipeline`.
- A new entry: **deployments and their statuses, read or written**: GitHub's
  `repos/{o}/{r}/deployments*` (deployments, their statuses) and an environment's deployment
  views, and GitLab's `projects/{id}/deployments*`, with any method, a `GET` included, and their
  GraphQL fields and mutations (ruling 4).

`dispatches` still belongs to `repository_dispatch`'s entry; `workflow_dispatch` leaves it by the
2026-12-01 row and the held act of ruling 1. The floor's proof (every floor request refused under
the most permissive policy, Cedar never asked) now covers deployments, their reads and GraphQL fields included, and no
longer covers `play` or pipeline create, which are proved held under that policy instead.

## §10 as amended: a new kind of refusal

§10's list gains one kind:

- **A `gh` intent `purlis forge` now covers:** "purlis now carries this through `purlis forge`,
  so `<gh command>` was refused. Run `<purlis forge command>`." The `gh` command and the
  `purlis forge` one are drawn from the request the route parsed, never from chat text, and are
  capped and drawn inert like the "no action" kind. It is not askable, names no rule `@id` and no
  family to loosen, and is counted under Settings › Policy, "Would have blocked", like the other
  kinds.

A held act of rulings 1 and 2 is not a refusal: it raises an Ask, as the held acts always have.

## Phasing

- Rulings 1 and 2 unblock the held CI starts of `purlis forge ci` (#8847) on the policy side, and
  set the GitHub and GitLab rows M81 builds (#7784, #7777's floor list).
- Ruling 3 is built with the first intent `purlis forge` covers at parity (#8848).
- Ruling 4 is built with the floor (#7777) and classified by the oracle (§3).

## What stays as it was

- The 2026-12-01 rule, its list of workflows, and the person's acceptance of that list.
- `repository_dispatch` and the pipeline triggers, on the floor.
- Every other floor entry, and every other held act.
- Reads have no action, and a request no row maps is still `NotOnList`, except a deployment
  read, which the floor now refuses (ruling 4).

## Rejected

- **#7784's permit for a dispatch on the default branch** with an allowlist of inputs: the
  2026-12-01 list already carries the dispatches a chat needs, and a permit would let a policy
  start a workflow with its secrets and no press.
- **Keeping `play` and pipeline create on the floor:** a chat that drives CI needs them, and the
  Ask shows the person every variable before anything runs.
- **Deployments as permit-required actions:** a deployment can start a workflow with an
  environment's secrets, and a status can mark one live; neither is a chat's to do.
- **Deployments on the floor as writes only**, leaving reads to `NotOnList`: the person ruled
  that a chat neither reads nor writes deployments, and `NotOnList` is not permanent.
- **Retiring a `gh` intent by a Cedar rule:** reads have no action, and a policy could loosen it.
