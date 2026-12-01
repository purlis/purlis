# Amendment, 2026-12-01: the route carries a workflow dispatch on a chat's own branch (#8381)

Amends D3d (the REST allowlist) and the amendment of 2026-11-27, "forge operations under policy",
§6, which keeps `workflow_dispatch` on the floor until "its own M81 row".

## What was wrong

`POST repos/{o}/{r}/actions/workflows/{id|file}/dispatches` was refused as the repo's
administration, because `dispatches` is on `rest.rs`'s `ADMIN` list. Two chats needed it: a
steward recovering a missed weekly schedule, and a lane whose draft pull request skips its story
shards (#7335) and that marked the pull request ready only to get them to run.

## Decision

The person's ruling of 2026-12-01. The route carries GitHub's `workflow_dispatch` from a chat
**only when the body's `ref` is a branch the chat owns**, decided as update-branch decides a
pull request's head (#7526, #8356):

- the branch is the recorded repo's own (no `owner:branch`, never a fork's);
- it is not the default branch nor a protected one (`AllowedRepo::protects`);
- the forge says what its tip is now (`ObjectRepo::branch_tip`), and that tip is the one the
  owned-tip record holds for this chat (not one held by the person's Allow), or, with no tip of
  the chat's on it, the chat holds the branch in a branch folder of its own at that very commit
  (the held-head rule, `HeldHeads`). A tip the forge cannot say refuses.

`ref` is a branch name or `refs/heads/<branch>`. A tag (`refs/tags/…`), any other `refs/…`, and a
name that reads as a commit SHA (7 to 40 hex digits) are refused. The body is a JSON object of
`ref` and, optionally, `inputs`, which pass through unchanged; any other key is malformed, and no
query is carried. Each refusal is `Refusal::WorkflowDispatch(DispatchRef)`, whose advice names
why: no `ref`, not a branch, the default branch, a protected branch, a fork, not owned.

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

GitHub reads a bare `ref` as a branch or a tag. A tag the person made with the same name as the
chat's branch would make the forge's choice the one that runs. A chat cannot make a tag (D8), so
this needs the person's own tag of that name.
