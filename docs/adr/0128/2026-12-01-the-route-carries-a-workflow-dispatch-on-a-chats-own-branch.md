# Amendment, 2026-12-01: the route carries a workflow dispatch on a chat's own branch (#8381)

Amends D3d (the REST allowlist) and the amendment of 2026-11-27, "forge operations under policy",
§6, which keeps `workflow_dispatch` on the floor until "its own M81 row".

## What was wrong

`POST repos/{o}/{r}/actions/workflows/{id|file}/dispatches` was refused as the repo's
administration, because `dispatches` is on `rest.rs`'s `ADMIN` list. Two chats needed it: a
steward recovering a missed weekly schedule, and a lane whose draft pull request skips its story
shards (#7335) and that marked the pull request ready only to get them to run.

## Decision

The person's rulings of 2026-12-01. The route carries GitHub's `workflow_dispatch` from a chat
**only for a workflow the project lists, and only when the body's `ref` is a branch the chat
owns**, decided as update-branch decides a pull request's head (#7526, #8356):

- **the workflow is on the project's list** for this repo (`[workflow_dispatch]` in the committed
  settings file, below), named in the path by its file name (`stories.yml`). A numeric workflow id is
  refused (`DispatchRef::ById`): purlis cannot tell which file it names without asking the forge.
  A name with a `/`, an encoded `/` (`%2F`, or `%252F` once decoded), a `\` or a `..` is
  malformed. A workflow not on the list is refused (`DispatchRef::NotListed`): *this workflow is
  not on the project's list of workflows a chat may start; the person adds it in settings*;
- the branch is the recorded repo's own (no `owner:branch`, never a fork's);
- it is not the default branch nor a protected one (`AllowedRepo::protects`);
- the forge says what its tip is now (`ObjectRepo::branch_tip`), and that tip is the one the
  owned-tip record holds for this chat (not one held by the person's Allow), or, with no tip of
  the chat's on it, the chat holds the branch in a branch folder of its own at that very commit
  (the held-head rule, `HeldHeads`). A tip the forge cannot say refuses.

`ref` is a branch name or `refs/heads/<branch>`. A tag (`refs/tags/…`), any other `refs/…`, and a
name that reads as a commit SHA (7 to 40 hex digits) are refused. **The forge is always sent
`refs/heads/<branch>`**, never the bare name, so a branch named `heads/main` or `tags/v1`, or a tag
with the same name as the branch, cannot make GitHub run anything but the branch that was checked.
The body is a JSON object of `ref` and, optionally, `inputs`, which pass through unchanged, as the
chat chooses them; any other key is malformed, and no query is carried. Each refusal is
`Refusal::WorkflowDispatch(DispatchRef)`, whose advice names why: not listed, a numeric id, no
`ref`, not a branch, the default branch, a protected branch, a fork, not owned.

### The list of workflows a chat may start

**Why it exists.** A dispatched workflow runs the branch's code with that workflow's own secrets
and permissions. A workflow that never ran branch code before, such as one that runs only on a
schedule with a write token, would run whatever the chat put on its branch, with that token. So
**only a workflow that already runs branch code, on `pull_request` or `push`, belongs on the
list**: dispatching it gives the chat nothing a push of the same branch does not already give it.

**Where it is.** The project's committed settings file (`charter.toml`):

```toml
[workflow_dispatch]
"purlis/purlis" = ["stories.yml"]
```

Each key is a GitHub repo's `owner/name`, each value the workflow file names a chat may start
there. A key that is not `owner/name`, and a name that is not a workflow file's
(`[A-Za-z0-9._-]`, ending `.yml` or `.yaml`, not starting with `.`, no `..`), add nothing.
**Absent, nothing is dispatchable.**

**Adding one is the person's change.** The list is read as `[policy]` is
(`enforcement::dispatchable_workflows_in_force`): from the file at the plane root's `HEAD`, never
the working tree's or `charter.local.toml`, and **never more than this person accepted**, kept with
the policy acceptance. A workflow a commit adds waits for the person's press in the window
(*`workflow_dispatch owner/name:file`, from refused to dispatchable*); one a commit drops is refused
at once, for a chat already running too: the route reads the list at **every** dispatch, never once
when the chat starts (round 3), as it reads a branch's owned tip, the pin and the merge stance. A
file that does not read, or a `[policy]` holding a value purlis cannot read, lists none.
An acceptance kept before this list existed lists none, so a project's list waits for one press.

The operation is `Class::WorkflowDispatch`, the M81 table's `ci.dispatch` row in the family
`guards.forge` when that table is built. It joins the class of new abilities (§5 of the
2026-11-27 amendment) by this ruling.

## What does not change

- **Workflow files are unchanged.** A dispatch runs a workflow that is already on the branch; a
  push that changes `.github/workflows` is still held for the person (#8265).
- **`repository_dispatch`** (`POST repos/{o}/{r}/dispatches`) stays on the floor as
  administration: its payload is the caller's choosing.
- **GitLab.** A pipeline trigger (`POST pipeline`, `trigger/pipeline`) is not carried, and its
  refusal says it is a separate question (`DispatchRef::GitLab`).
- Nothing else on the `ADMIN` list moves: only this one route is read before it.

## Residue

- A listed workflow runs at the branch's tip with its own secrets, which is the point. The list's
  rule (only workflows that already run branch code) is the person's to keep: purlis does not read
  a workflow's triggers to check it.
- A dispatch's `inputs` are the chat's to choose, and a job gated on
  `github.event_name == 'workflow_dispatch'` runs only under a dispatch, so a pull request or a
  push never exercised it. Whoever lists a workflow reads those jobs and inputs too.
- Hardening a workflow such as `ci-health.yml` itself is a separate workflow change for the person.
